# ps3

S3 Compatible 스토리지 기능·성능 검증 CLI. TESTCore(.NET)를 Rust로 옮겨 `v1.0.0`에서 이식을 마쳤고, 2026-12-05부터 TESTCore와 별개로 개발한다. 이식 당시 계획과 단계는 [RUST_MIGRATION.md](RUST_MIGRATION.md)(읽기 전용 기록)에 있다.

## 호환 원칙

-   TESTCore와의 CLI 옵션 이름·콘솔 출력 호환은 지키지 않아도 된다.
-   `config.ini` 형식, Controller·Worker HTTP 계약, 통계 측정 구간(`TimeWatcher`, `UpDownStats`), 체크섬·서명 결과는 사용자 결정 없이 바꾸지 않는다.
-   기존 동작에 버그가 있어 보이면 임의로 고치지 말고 사용자에게 알린 뒤 결정을 따른다.

## 구조

-   cargo workspace. 크레이트는 `crates/<이름>`에 두고 패키지 이름은 `ps3-<이름>`으로 한다.
-   비동기 런타임은 `tokio`, 취소는 `tokio_util::sync::CancellationToken`으로 통일한다.
-   라이브러리 크레이트의 오류는 `thiserror`, 바이너리는 `anyhow`를 쓴다.
-   명령행은 `ps3 <분류> [<하위 분류>] <명령>` 하위 명령 체계다. 명령 트리와 옵션 표는 `crates/cli/src/cli.rs` 한 곳에 있고, 셸 자동완성도 여기서 만든다.
-   `unsafe`는 쓰지 않는다(`unsafe_code = "deny"`). 예외는 `crates/cli/src/main.rs`의 Linux(musl) 할당기 옵션 설정 한 곳뿐이다.

## 작업 규칙

-   변경 후 반드시 실행하고 모두 통과시킨다:
    ```bash
    cargo fmt --all
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    ```
-   회귀 테스트는 `tests/regression/`에 있다. 동작을 의도해서 바꿨으면 기준 출력을 갱신하고 diff를 검토한다([tests/regression/README.md](tests/regression/README.md)).
-   커밋은 기능 단위로 하나씩, 메시지는 한국어로 쓴다.

## 빌드·배포

-   Linux 실행 파일과 RPM은 `pwsh ./build-linux.ps1`로 만든다(Docker `rust:alpine`, musl 정적 바이너리, 컨테이너 안 절차는 `packaging/linux-build.sh`). 배포는 기본 대상 장비에 RPM을 올려 `rpm -Uvh`로 설치하며(RedHat 계열: CentOS 7.9·Rocky 8.10·10.1, CentOS 7 때문에 RPM은 gzip 압축), 빌드만 할 때는 `-SkipDeploy`. RPM 구성은 `crates/cli/Cargo.toml`의 `[package.metadata.generate-rpm]`.
-   릴리스는 주석 태그 `vX.Y.Z`를 단 뒤 빌드한다. 버전 문자열은 `태그_커밋수_해시`다. 절차는 [docs/operations.md](docs/operations.md#릴리스).

## 개발 환경

-   Windows에서는 cargo를 PowerShell에서 실행한다. Git Bash의 `/usr/bin/link`가 MSVC `link.exe`를 가려 링크가 실패한다.
-   MSVC 타깃(`x86_64-pc-windows-msvc`)을 쓰며 Visual Studio Build Tools의 C++ 워크로드가 필요하다.
