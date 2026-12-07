# 운영 절차

ps3의 빌드·배포, 릴리스, 기준 출력 갱신, 성능 측정 절차를 정리한다.

## 빌드와 배포

### Windows

PowerShell에서 실행한다(Git Bash의 `/usr/bin/link`가 MSVC `link.exe`를 가려 링크가 실패한다). Rust stable과 Visual Studio Build Tools의 C++ 워크로드가 필요하다.

```powershell
cargo build --release
```

산출물은 `target\release\ps3.exe`다. 이 파일 하나와 `config.ini`만 옮기면 되고 .NET 런타임은 필요 없다.

### Linux (정적 musl 바이너리)

Windows 실행 파일(`.exe`)은 Linux에서 쓸 수 없다. Docker Desktop이 있는 Windows에서 저장소 루트의 `build-linux.ps1`(TESTCore `build.ps1`·`upload.ps1`과 같은 흐름)을 실행하면 `rust:alpine` 컨테이너에서 `x86_64-unknown-linux-musl` 정적 바이너리를 만들고 배포까지 한다. 대상 장비의 glibc 버전과 무관하게 실행되고 런타임 설치도 필요 없다.

```powershell
pwsh ./build-linux.ps1                 # 빌드 후 기본 대상(root@192.168.11.156:/root/workspace/ps3)에 배포
pwsh ./build-linux.ps1 -SkipDeploy     # 빌드만
pwsh ./build-linux.ps1 -Targets root@192.168.31.103:/root/workspace/ps3, root@192.168.31.104:/root/workspace/ps3
```

1.  정리: `dist/linux/ps3/`와 이전 압축 파일을 지운다(빌드 캐시 `target/linux`는 남긴다).
2.  빌드·RPM: 컨테이너 안에서 `packaging/linux-build.sh`를 실행한다. 버전은 `태그_커밋수_해시`다(컨테이너에 `git`을 설치해 계산한다). 할당기는 musl 기본 할당기 대신 mimalloc을 쓴다(`v1.0.1`부터, [성능 분석](perf/2026-10-08-s3gw-155.md#put-분석)). 빌드한 실행 파일로 bash·zsh·fish 자동완성 스크립트를 만들고 `cargo-generate-rpm`(처음 한 번 `target/linux/tools`에 설치)으로 `dist/linux/ps3-<태그>-<커밋수>.g<해시>.x86_64.rpm`을 만든다. RPM 구성은 `crates/cli/Cargo.toml`의 `[package.metadata.generate-rpm]`에 있다.
3.  추가 파일: `sample.ini`, `controller.sample.ini`, `worker.sample.ini`를 함께 둔다.
4.  압축: `dist/linux/ps3_<버전>.tar.gz`(실행 권한 포함).
5.  배포: tar.gz 내용(RPM 아님)을 올린다. 대상마다 디렉터리가 없으면 만들고(`mkdir -p`), 파일을 올리고, 실행 권한을 준 뒤 `--version`으로 확인한다. 대상 장비의 `config.ini`는 올리지도 덮어쓰지도 않으므로 장비마다 직접 둔다. ssh 키 인증(`BatchMode`)이 되어 있어야 한다.

RPM으로 설치할 때는 RPM 파일을 장비에 복사한 뒤 `rpm -Uvh ps3-*.rpm`으로 설치한다. `/usr/bin/ps3`, `/etc/ps3/config.ini`(업그레이드 때 보존), 자동완성이 설치되고 로그는 `/var/log/ps3/`에 쌓인다([README](../README.md#설치-rpm)).

컨테이너 안에서 직접 만들 때는 다음과 같다.

```bash
apk add --no-cache musl-dev gcc git
cargo build --release --target x86_64-unknown-linux-musl
```

### 변경 후 검증

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## 릴리스

버전 문자열은 `태그_커밋수_해시`(예: `v1.0.0_101_289204a`)이며 `--version`으로 확인한다. 태그가 없으면 `v0.0.0`으로 나온다.

1.  변경 후 검증(위)을 통과시키고 커밋한다.
2.  주석 태그를 단다: `git tag -a vX.Y.Z -m "ps3 X.Y.Z: <요약>"`
3.  `pwsh ./build-linux.ps1`로 빌드·배포한다. 압축본은 `dist/linux/ps3_<버전>.tar.gz`다. Windows용은 `cargo build --release`.
4.  원격 저장소에 커밋과 태그를 올린다: `git push origin main vX.Y.Z`

| 버전 | 커밋 | 내용 |
| --- | --- | --- |
| `v1.0.0` | `289204a` | TESTCore(.NET, `v1.1.0`) 이식 완료. 성능 비교는 [docs/perf/2026-10-08-ksan.md](perf/2026-10-08-ksan.md) |
| `v1.0.1` | (태그 참조) | Linux 정적 빌드의 할당기를 mimalloc(메모리 즉시 반환)으로 변경: Put 처리량 .NET과 동등, 요청당 CPU 감소. [docs/perf/2026-10-08-s3gw-155.md](perf/2026-10-08-s3gw-155.md) |

## 기준 출력 갱신

동작을 의도해서 바꿨거나 새 사례를 추가했을 때 회귀 테스트 기준 출력을 다시 만드는 방법은 [tests/regression/README.md](../tests/regression/README.md)의 "기준 출력 갱신"을 따른다.

## 성능 측정

부하 테스트는 `load-test` 스킬(`.claude/skills/load-test`)로 실행·모니터링·결과 수집을 한다. 사용법은 [README](../README.md)에 있다. 이전 .NET 대비 비교 결과는 [docs/perf](perf/)에 기록으로 남아 있다.
