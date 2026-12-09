//! 실행 흐름: 인자 파싱, 설정 로딩, 명령 실행 (TESTCore `Util/TestCoreApplication.cs`).

use std::time::Instant;

use ps3_distributed::DistributedArgs;
use ps3_distributed::contracts::RunOptions;
use ps3_s3::{ChecksumAlgorithm, S3Client};
use tracing::{error, info};

use crate::bootstrap;
use crate::cli::{self, Invocation};
use crate::dispatch::{self, CommandContext};
use crate::menu::MenuList;
use crate::options::CommandOptions;
use crate::version::version_info;

/// 원본 `ERROR_NORMAL`.
pub const ERROR_NORMAL: i32 = -1;

/// 원본 `Distributed.DistributedApplication.RunAsync(commandOptions)`와 그 예외 처리
/// (`분산 실행 오류: {메시지}`, 종료 코드 -1).
fn run_distributed(mut options: CommandOptions, worker: bool) -> i32 {
    // 원격 실행에서는 자격 증명이 debug 로그로 출력되지 않게 한다(Worker는 진단 출력에 `debug`를 쓴다).
    let debug = options.debug;
    let test_type = match options.menu {
        MenuList::Prepare => Some("Prepare"),
        MenuList::PutTest => Some("Put"),
        MenuList::GetTest => Some("Get"),
        MenuList::DeleteTest => Some("Delete"),
        MenuList::MixTest => Some("Mix"),
        _ => None,
    };
    let args = DistributedArgs {
        worker,
        controller: !worker,
        menu_selected: options.menu != MenuList::None,
        debug,
        config_path: options.config_path.clone().unwrap_or_default(),
        save: options.save.clone(),
        run_options: RunOptions {
            test_type,
            check: options.check,
            start: options.start_count,
            random: options.random,
            bulk: options.bulk,
            count: options.count,
        },
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio 런타임");
    let result = runtime.block_on(ps3_distributed::run(args, || {
        if !worker {
            options.debug = false;
        }
        bootstrap::load(&mut options)
    }));
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("분산 실행 오류: {}", e.message);
            ERROR_NORMAL
        }
    }
}

/// 명령행 인자(프로그램 이름 제외)로 애플리케이션을 실행하고 종료 코드를 돌려준다.
pub fn run(args: &[String]) -> i32 {
    let mut options = match cli::parse(args) {
        Ok(Invocation::Run(options)) => options,
        Ok(Invocation::Worker(options)) => return run_distributed(resolve_config(options), true),
        Ok(Invocation::Controller(options)) => {
            return run_distributed(resolve_config(options), false);
        }
        Ok(Invocation::User(action, config_path)) => {
            let path = config_path.unwrap_or_else(bootstrap::default_config_path);
            return crate::user::run(action, &path);
        }
        Ok(Invocation::Completion(shell)) => {
            cli::write_completion(shell, &mut std::io::stdout());
            return 0;
        }
        Ok(Invocation::Version) => {
            println!("{}", version_info());
            return 0;
        }
        Ok(Invocation::Help) => {
            println!("{}", cli::build().render_help());
            return 0;
        }
        // 도움말(인자 없이 실행한 경우 포함, 종료 코드 0)과 잘못된 인자(2).
        Err(e) => {
            let _ = e.print();
            return match e.kind() {
                clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => 0,
                _ => e.exit_code(),
            };
        }
    };
    options = resolve_config(options);

    let started = Instant::now();
    info!("Main start");
    let config = bootstrap::load(&mut options);
    if config.is_none() {
        println!(
            "설정 파일을 불러오지 못했습니다: {}",
            options.config_path.as_deref().unwrap_or("")
        );
        return ERROR_NORMAL;
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio 런타임");
    let result = runtime.block_on(async {
        let client = config.as_ref().map(|config| {
            S3Client::from_user(
                &config.main_user,
                options.admin,
                config.main.retry_count,
                options.menu == MenuList::PutObject
                    && options.checksum_type != ChecksumAlgorithm::None,
            )
        });
        let mut context = CommandContext {
            config,
            options,
            client,
            cancel: tokio_util::sync::CancellationToken::new(),
        };
        dispatch::execute(&mut context).await
    });
    let result = match result {
        Ok(result) => result,
        Err(e) => {
            error!("{e}");
            return ERROR_NORMAL;
        }
    };
    info!("Main complete time = {}ms", started.elapsed().as_millis());
    result
}

/// `--config`를 주지 않았으면 기본 설정 파일 경로를 채운다.
fn resolve_config(mut options: CommandOptions) -> CommandOptions {
    if options.config_path.is_none() {
        options.config_path = Some(bootstrap::default_config_path());
    }
    options
}
