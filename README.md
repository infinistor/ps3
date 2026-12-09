# ps3

Controller·Worker 분산 부하 테스트와 CSV 통계 수집은 [분산 테스트 사용법](DISTRIBUTED.md)을 참고하세요. 설정 예제: [일반](sample.ini), [Controller](controller.sample.ini), [Worker](worker.sample.ini). 빌드·배포·전환·롤백 절차는 [운영 절차](docs/operations.md)에 있습니다.

Claude Code에서 부하 테스트 실행·서버 모니터링·결과 수집을 자동화하려면 [부하 테스트 스킬](#claude-code-부하-테스트-스킬-load-test)을 참고하세요.

S3 Compatible 스토리지에 접근하고 기능·성능을 검증하기 위한 CLI 도구. 기존 .NET 기반 TESTCore를 Rust로 옮긴 것으로, 지금은 이 저장소에서 독립적으로 개발한다([이력](#이력과-회귀-테스트)).

## 용도

-   CLI로 S3 Compatible 스토리지에 접근하기 위한 솔루션
-   KSAN 확장 API 지원 (tagindex / tagsearch, admin 모드)
-   부하 테스트 및 기능 검증 테스트 제공
-   ifsMover 테스트 지원

## 빌드 및 실행

```bash
git clone https://github.com/infinistor/ps3.git
cd ps3
cargo build --release
```

-   요구 사항: Rust stable. Windows에서는 Visual Studio Build Tools의 C++ 워크로드(MSVC 타깃 `x86_64-pc-windows-msvc`)가 필요하며, cargo는 PowerShell에서 실행한다(Git Bash의 `/usr/bin/link`가 MSVC `link.exe`를 가려 링크가 실패한다).
-   Release 빌드 산출물: `target/release/ps3`(Windows는 `ps3.exe`). 런타임 설치는 필요 없다.
-   Windows 실행 파일(`.exe`)은 Linux에서 쓸 수 없다. Linux용 정적 바이너리(musl)는 Docker Desktop이 있으면 `pwsh ./build-linux.ps1`로 빌드해 RPM으로 묶고 테스트 장비에 설치한다(기본 대상 `root@192.168.11.156`, `-SkipDeploy`면 빌드만, 대상은 `-Targets`로 지정. [운영 절차](docs/operations.md#linux-정적-musl-바이너리) 참고). `rust:alpine` 컨테이너에서 직접 만들 때는 다음과 같다.
    ```bash
    cargo build --release --target x86_64-unknown-linux-musl
    ```

### 명령 형식

`ps3 <분류> [<하위 분류>] <명령> [옵션]` 형식이다(`aws s3api`와 비슷하다).

```bash
ps3 bucket list
ps3 object put -b test-bucket -k test.txt -f ./test.txt
ps3 bucket cors put -b test-bucket -f cors.json
ps3 test prepare --thread 10 --count 1000 --size 1M
ps3 controller -c controller.ini prepare
```

-   어느 단계에서든 `-h, --help`를 붙이면 그 단계의 하위 명령이나 옵션이 출력된다. 명령마다 쓰는 옵션만 보이고, 필수 옵션이 빠지면 실행 전에 오류로 알려 준다. 설정 파일 항목 설명과 JSON 입력 예제도 명령 도움말 끝에 나온다.
    ```bash
    ps3 --help
    ps3 bucket --help
    ps3 object put --help
    ```
-   공통 옵션(`-c, --config`, `--user`, `--url`, `--access-key`, `--secret-key`, `--admin`, `--debug`)은 어느 명령에나 붙일 수 있다.
-   버전: `ps3 --version`(또는 `-v`, `ps3 version`).
-   전체 명령은 아래 [명령 목록](#명령-목록)에 있다. 옛 옵션식 명령(`--list-objects`, `--test-put` 등)은 v1.0.x까지만 쓸 수 있다.

### 셸 자동완성

RPM으로 설치하면 bash·zsh·fish 자동완성이 함께 설치된다(bash는 `bash-completion` 패키지가 있어야 하며, 설치 뒤 새 셸에서 적용된다). 직접 설치할 때는 다음과 같다.

```bash
ps3 completion bash > /etc/bash_completion.d/ps3     # 또는 ~/.local/share/bash-completion/completions/ps3
ps3 completion zsh > "${fpath[1]}/_ps3"
ps3 completion fish > ~/.config/fish/completions/ps3.fish
```

PowerShell은 `ps3 completion powershell | Out-String | Invoke-Expression`을 프로필에 넣는다.

## 설치 (RPM)

`pwsh ./build-linux.ps1`이 만든 `dist/linux/ps3-<버전>-<릴리스>.x86_64.rpm`을 설치한다(정적 바이너리라 의존 패키지가 없다). RedHat 계열 x86_64 대상이며 CentOS 7.9, Rocky 8.10, Rocky 10.1에서 확인했다. `pwsh ./build-linux.ps1`을 `-SkipDeploy` 없이 실행하면 대상 장비에 올려 설치까지 한다.

```bash
rpm -Uvh ps3-1.0.1-115.g20629ea.x86_64.rpm
```

| 경로 | 내용 |
| --- | --- |
| `/usr/bin/ps3` | 실행 파일 |
| `/etc/ps3/config.ini` | 설정 파일(`sample.ini`). 업그레이드해도 고친 내용은 보존된다 |
| `/usr/share/bash-completion/completions/ps3` 등 | bash·zsh·fish 자동완성 |
| `/usr/share/doc/ps3/` | `sample.ini`, `controller.sample.ini`, `worker.sample.ini` |
| `/var/log/ps3/` | 로그(`yyyy-MM-dd.log`). root가 아니면 `PS3_LOG_DIR`로 쓸 수 있는 경로를 지정한다 |

## 설정 파일

기본적으로 현재 디렉터리의 `config.ini`를 읽고, 없으면 `/etc/ps3/config.ini`(RPM 설치)를 읽는다. `-c, --config <경로>`로 변경할 수 있으며, **설정 파일을 읽지 못하면 실행이 중단된다.** `sample.ini`를 복사해서 사용한다.

### 사용자 섹션

| 섹션 | 키 | 설명 |
| --- | --- | --- |
| `[Main User]` | `URL`, `AccessKey`, `SecretKey`, `RegionName` | 기본 대상 사용자 |
| `[Alt User]` | `URL`, `AccessKey`, `SecretKey`, `RegionName` | 비교/복제 테스트의 상대 사용자 |

`--user <섹션 이름>`을 지정하면 해당 이름의 섹션을 Main User 대신 사용한다. 따라서 사용자 섹션은 임의의 이름으로 여러 개 정의할 수 있다. 없는 섹션 이름을 주면 실행하지 않고 오류로 끝난다.

사용자 섹션(`AccessKey` 키가 있는 섹션)은 `ps3 user`로 관리할 수 있다. 파일은 바꿀 줄만 고치므로 주석·순서·BOM·줄바꿈 형식은 그대로 남는다. RPM 설치본의 `/etc/ps3/config.ini`를 고치려면 root 권한이 필요하다.

```text
$ ps3 user list
설정 파일: /etc/ps3/config.ini
이름        URL                    Region  Access Key       구분
Main User   http://localhost:8080          aaaaaaaaaaaaaaa  기본
Alt User    http://localhost:8080          aaaaaaaaaaaaaaa  보조

$ ps3 user add "Bench User"          # 새 사용자: 항목마다 묻는다
URL: http://192.168.11.151:8080
Access Key: AK123
Secret Key:                          # 입력 내용은 보이지 않는다
Region []:
[Bench User] 추가됨 (/etc/ps3/config.ini)

$ ps3 user add "Main User"           # 있는 사용자: [ ]에 현재 값, Enter면 그대로
URL [http://localhost:8080]: http://192.168.11.151:8080
Access Key [aaaaaaaaaaaaaaa]:
Secret Key [****aaaa]:
Region []:
[Main User] 수정됨: URL (/etc/ps3/config.ini)
```

| 명령 | 설명 |
| --- | --- |
| `user list` | 사용자 목록(Secret Key는 출력하지 않는다) |
| `user add <이름>` | 추가·수정. `--url`, `--access-key`, `--secret-key`, `--region`으로 준 항목은 묻지 않는다. 터미널이 아니면 묻지 않고, 새 사용자에 필요한 값이 빠지면 오류로 끝난다 |
| `user remove <이름> [-y]` | 삭제(확인을 묻는다). `Main User`, `Alt User`는 지울 수 없다 |
| `user check <이름>` | ListBuckets를 보내 접속과 키를 확인한다 |

### 기능별 섹션

| 섹션 | 키 |
| --- | --- |
| `[Default]` | `BucketName`, `ThreadPrefix`, `ObjectPrefix`, `FilePath`, `TargetPath`, `FileSize`, `PartSize`, `Retry`, `IsAdmin` |
| `[UpDown]` | `ReadRatio`, `WriteRatio`, `DeleteRatio`, `ThreadCount`, `FileCount`, `DivisionCount`, `Times`, `BucketType`, `ETagCheck`, `UseChunkEncoding` |
| `[ListObj]` | `Prefix`, `Prepare`, `Times`, `FileCount`, `ThreadCount` |
| `[Compare]` | `SourceBucket`, `TargetBucket`, `DeleteMarker`, `ETagCheck`, `ChecksumCheck`, `VersionCheck`, `MetadataCheck`, `ReplicationCheck`, `TagCheck` |
| `[Mover]` | `URL`, `User`, `SourceBucket`, `TargetBucket`, `FileCount`, `MaxFileSize` |
| `[UsedSize]` | `BucketPrefix`, `FileSize`, `PartSize` |
| `[Duplicate]` | `ObjectPath`, `LoopCount`, `ObjectCount` |
| `[MultiSystem]` | `MultiGatewayURL`, `OldSystemURL`, `NewSystemURL`, `FileCount`, `ThreadCount`, `BucketType` |
| `[AccessIps]` | `S3URLs`, `Volume`, `MainUser`, `SubUser`, `BucketPrefix`, `TestListPath`, `AllFailed`, `JenkinsTestName`, `Password` |
| `[DB]` | `Host`, `Port`, `User`, `Password`, `Database` |
| `[Portal]` | `URL`, `ApiKey` |
| `[Jenkins]` | `Host`, `Port`, `JenkinsPort`, `User`, `Password`, `Database` |

`FileSize`, `PartSize`는 `1K`, `10M`, `1G` 형식의 단위 표기를 사용한다.

`[UpDown] BucketType` 값

| 값 | 동작 |
| --- | --- |
| 0 | 설정 없음 |
| 1 | 단일 버킷 업로드 |
| 2 | 스레드당 버킷 |
| 3 | 날짜당 폴더 |
| 4 | Prefix |
| 5 | 현재 시각 기준 생성 |

### 명령행 우선 적용 옵션

아래 옵션을 지정하면 설정 파일 값을 덮어쓴다.

| 옵션 | 덮어쓰는 설정 |
| --- | --- |
| `--admin` | `[Default] IsAdmin` |
| `-b, --bucket` | `[Default] BucketName` |
| `--thread-prefix` | `[Default] ThreadPrefix` |
| `--prefix` | `[Default] ObjectPrefix` |
| `--size` | `[Default] FileSize` |
| `-p, --path` | `[Default] FilePath` |
| `--target-path` | `[Default] TargetPath` |
| `--bucket-type` | `[UpDown] BucketType` |
| `--thread` | `[UpDown] ThreadCount` |
| `--count` | `[UpDown] FileCount` |
| `--times` | `[UpDown] Times` |
| `-r, --read` / `-w, --write` / `-d, --delete` | `[UpDown] ReadRatio` / `WriteRatio` / `DeleteRatio` |
| `--md5sum` | `[UpDown] ETagCheck` |
| `--use-chunk-encoding` | `[UpDown] UseChunkEncoding` |
| `-s, --save` | 결과 저장 경로 |
| `--url` / `--access-key` / `--secret-key` | Main User의 접속 정보 |
| `--user` | Main User로 사용할 섹션 이름 |

## 명령 분류

| 분류 | 설명 |
| --- | --- |
| `ps3 bucket` | 버킷 API와 버킷 설정(`bucket cors get` 등), 정리(`bucket clear`, `clear-current`, `clear-noncurrent`, `clear-markers`, `clear-all`), KSAN 태그 인덱스(`bucket tag-index`) |
| `ps3 object` | 객체 API와 객체 설정(`object tagging put` 등), 상위 API 업로드·다운로드 |
| `ps3 multipart` | 멀티파트 업로드 API |
| `ps3 backend` | S3backend 서비스 일시정지·재개 |
| `ps3 test` | 부하 테스트(`prepare`, `put`, `get`, `delete`, `mix`, `all` 등)와 기능 테스트(`compare`, `replication`, `used-size`, `mover` 등) |
| `ps3 local` | 로컬 파일시스템 I/O 테스트(S3 없이) |
| `ps3 controller` / `ps3 worker` | 분산 부하 테스트 ([DISTRIBUTED.md](DISTRIBUTED.md)) |
| `ps3 user` | config.ini 사용자 관리([사용자 섹션](#사용자-섹션)) |
| `ps3 completion` | 셸 자동완성 스크립트 출력 |

## Claude Code 부하 테스트 스킬 (`/load-test`)

Claude Code에서 `/load-test`로 Linux 클라이언트의 ps3 부하 테스트를 실행하고, 서버·클라이언트 자원 사용량을 모니터링한 뒤 결과를 수집한다. 스킬은 저장소의 `.claude/skills/load-test/`에 있으며 pull 받으면 바로 사용할 수 있다. 절차 세부는 [SKILL.md](.claude/skills/load-test/SKILL.md)를 참고한다.

```text
/load-test servers=p-ksan-node-1,p-ksan-node-2 clients=192.168.31.191 type=put size=1M thread=50 prefix=FILE bucket=bench times=300
/load-test config=tests/ksan-mix.conf thread=100
```

-   필수 입력: `servers`, `clients`(ssh 별칭·IP·user@host, 쉼표 구분), `type`(prepare/put/get/delete/mix 등), `size`, `thread`(클라이언트 1대당), `prefix`, `bucket`
-   종류별 필수: prepare·get은 `count`, put·get·mix는 `times`(초). mix 비율은 `read`/`write`/`delete`
-   설정 파일 형식과 기본값은 [run.conf.sample](.claude/skills/load-test/templates/run.conf.sample)을 참고한다. 명령행 값이 설정 파일보다 우선한다.
-   S3 접속 정보는 클라이언트의 `ps3_config`(기본 `/etc/ps3/config.ini`)에서 읽는다.

수집 항목

| 대상 | 항목 |
| --- | --- |
| 서버 | CPU used·iowait, load 1/5/15, 메모리 used, swap used |
| 클라이언트 | 위 항목 + ps3 프로세스 CPU·RSS·스레드 수, ps3 결과(`--save` JSON)와 로그 |

-   실행 중에는 iowait·메모리 사용률, 테스트 전 대비 swap 증가량, 로그 ERROR, 비정상 종료를 감지해 경보를 표시한다.
-   결과는 수집 호스트(기본: 첫 번째 클라이언트)의 `/root/ps3-results/<RunId>/`에 저장하고 `summary.md`·`summary.json`을 만든다. PC의 `.testruns/<RunId>/`에도 사본이 남는다.
-   스크립트는 직접 실행할 수도 있다: `bash .claude/skills/load-test/scripts/run.sh check|start|status|wait|collect|abort`

사전 조건

-   PC에서 모든 서버·클라이언트로 ssh 키 인증(비밀번호 없이, known_hosts 등록 완료) 접속이 가능해야 한다.
-   PC에 Git Bash(또는 bash)와 `python`이 필요하다.
-   클라이언트에 ps3 RPM이 설치되어 있어야 한다(기본 `/usr/bin/ps3`, `/etc/ps3/config.ini`. `pwsh ./build-linux.ps1`이 배포할 때 설치하는 경로다). 경로가 다르면 `ps3_cmd`, `ps3_config`로 지정한다.
-   클라이언트가 2대 이상이면 객체 이름 충돌을 막기 위해 thread prefix 뒤에 `-<호스트>`가 붙는다. prepare와 get은 같은 클라이언트 목록으로 실행해야 한다.

## 명령 목록

명령 트리는 `crates/cli/src/cli.rs`의 `TREE`에 있다. 명령마다 받는 옵션은 `ps3 <명령> --help`로 확인한다.
#### `ps3 bucket`: 버킷 명령

| 명령 | 설명 |
| --- | --- |
| `list` | 버킷 목록 조회 |
| `list-directory` | 디렉터리 버킷 목록 조회 |
| `create` | 버킷 생성 |
| `delete` | 버킷 삭제 |
| `head` | 버킷 정보 조회 |
| `location` | 버킷 리전 조회 |
| `clear` | 버킷의 모든 객체 삭제 |
| `clear-current` | 버킷의 모든 현재 버전 객체 삭제 |
| `clear-noncurrent` | 버킷의 모든 이전 버전 객체 삭제 |
| `clear-markers` | 버킷의 모든 Delete Marker 삭제 |
| `clear-all` | 사용자의 모든 버킷에서 객체 삭제 |
| `versioning get` | 버저닝 설정 조회 |
| `versioning put` | 버저닝 설정 |
| `ownership get` | 소유권 설정 조회 |
| `ownership put` | 소유권 설정 |
| `ownership delete` | 소유권 설정 삭제 |
| `acl get` | 권한 조회 |
| `acl put` | 권한 설정 (--acl 또는 --file) |
| `analytics get` | 분석 설정 조회 |
| `analytics put` | 분석 설정 |
| `analytics delete` | 분석 설정 삭제 |
| `analytics list` | 분석 설정 목록 조회 |
| `cors get` | CORS 설정 조회 |
| `cors put` | CORS 설정 |
| `cors delete` | CORS 설정 삭제 |
| `encryption get` | 암호화 설정 조회 |
| `encryption put` | 암호화 설정 |
| `encryption delete` | 암호화 설정 삭제 |
| `encryption enable-sse-s3` | SSE-S3 기본 암호화 켜기 |
| `encryption disable-sse-s3` | SSE-S3 기본 암호화 끄기 |
| `inventory get` | 인벤토리 설정 조회 |
| `inventory put` | 인벤토리 설정 |
| `inventory delete` | 인벤토리 설정 삭제 |
| `inventory list` | 인벤토리 설정 목록 조회 |
| `lifecycle get` | 수명 주기 설정 조회 |
| `lifecycle put` | 수명 주기 설정 |
| `lifecycle delete` | 수명 주기 설정 삭제 |
| `logging get` | 로그 설정 조회 |
| `logging put` | 로그 설정 |
| `metrics get` | 메트릭 설정 조회 |
| `metrics put` | 메트릭 설정 |
| `metrics delete` | 메트릭 설정 삭제 |
| `metrics list` | 메트릭 설정 목록 조회 |
| `notification get` | 알림 설정 조회 |
| `notification put` | 알림 설정 |
| `policy get` | 정책 조회 |
| `policy put` | 정책 설정 |
| `policy delete` | 정책 삭제 |
| `policy status` | 정책 상태 조회 |
| `public-access-block get` | Public Access Block 조회 |
| `public-access-block put` | Public Access Block 설정 |
| `public-access-block delete` | Public Access Block 삭제 |
| `replication get` | 복제 설정 조회 |
| `replication put` | 복제 설정 (--target: 대상 버킷) |
| `replication delete` | 복제 설정 삭제 |
| `tagging get` | 태그 조회 |
| `tagging put` | 태그 설정 |
| `tagging delete` | 태그 삭제 |
| `website get` | 웹사이트 설정 조회 |
| `website put` | 웹사이트 설정 |
| `website delete` | 웹사이트 설정 삭제 |
| `object-lock get` | Object Lock 설정 조회 |
| `object-lock put` | Object Lock 설정 |
| `tag-index get` | 태그 인덱스 설정 조회 |
| `tag-index put` | 태그 인덱스 설정 |
| `tag-index delete` | 태그 인덱스 설정 삭제 |
| `tag-index search` | 객체 태그로 목록 조회 |

#### `ps3 object`: 객체 명령

| 명령 | 설명 |
| --- | --- |
| `list` | 객체 목록 조회 |
| `list-v2` | 객체 목록 조회(V2) |
| `list-versions` | 객체 버전 목록 조회 |
| `put` | 객체 업로드 |
| `put-dir` | 폴더 업로드 |
| `get` | 객체 다운로드 |
| `head` | 객체 정보 조회 |
| `copy` | 객체 복사 |
| `delete` | 객체 삭제 |
| `delete-many` | 여러 객체 삭제 (--file: 삭제 목록 JSON) |
| `restore` | 객체 복원 |
| `presign` | Presigned URL 생성(GET) |
| `change-storage-class` | 객체의 스토리지 클래스 변경 |
| `upload` | AWS 상위 API로 업로드 |
| `download` | AWS 상위 API로 다운로드 |
| `acl get` | 권한 조회 |
| `acl put` | 권한 설정 (--acl 또는 --file) |
| `tagging get` | 태그 조회 |
| `tagging put` | 태그 설정 |
| `tagging delete` | 태그 삭제 |
| `legal-hold get` | Legal Hold 조회 |
| `legal-hold put` | Legal Hold 설정(파일) |
| `legal-hold on` | Legal Hold 켜기 |
| `legal-hold off` | Legal Hold 끄기 |
| `retention get` | 보존 설정 조회 |
| `retention put` | 보존 설정 |

#### `ps3 multipart`: 멀티파트 업로드 명령

| 명령 | 설명 |
| --- | --- |
| `create` | 멀티파트 업로드 생성 |
| `upload-part` | 파트 업로드 |
| `upload-part-copy` | 파트 복사 |
| `complete` | 멀티파트 업로드 완료 (--file: 파트 목록 JSON) |
| `abort` | 멀티파트 업로드 중단 |
| `list` | 멀티파트 업로드 목록 조회 |
| `list-parts` | 파트 목록 조회 |
| `upload` | create + upload-part + complete를 한 번에 |

#### `ps3 backend`: S3backend 서비스 제어

| 명령 | 설명 |
| --- | --- |
| `pause` | 서비스 일시정지 |
| `resume` | 서비스 재개 |

#### `ps3 test`: 성능·기능 테스트 (설정 파일 값을 옵션으로 덮어쓴다)

| 명령 | 설명 |
| --- | --- |
| `prepare` | 정해진 수만큼 업로드(이미 있으면 건너뜀) |
| `prepare-dir` | 정해진 수만큼 폴더(디렉터리 마커) 생성 |
| `put` | PutObject 테스트 |
| `new-put` | prepare와 같고 요청마다 새 클라이언트 생성 |
| `head` | HeadObject 테스트 |
| `get` | GetObject 랜덤 테스트 (먼저 prepare 필요) |
| `get-v2` | GetObject 순차 테스트 (먼저 prepare 필요) |
| `get-v3` | ListObjects 뒤 GetObject 테스트 |
| `get-all` | GetObject 전체 순차 테스트 |
| `new-get` | get-v2와 같고 요청마다 새 클라이언트 생성 |
| `delete` | DeleteObject 테스트 |
| `delete-v2` | prepare한 객체를 순차로 모두 삭제 |
| `new-del` | delete-v2와 같고 요청마다 새 클라이언트 생성 |
| `delete-version` | 버전 객체 삭제 테스트 |
| `delete-directory` | ListObjects로 디렉터리 삭제 테스트 |
| `mix` | Put·Get을 비율대로 정해진 시간 동안 |
| `mix-v2` | 읽기·쓰기 스레드를 따로 두고 테스트 (먼저 prepare 필요) |
| `new-mix` | all과 같고 요청마다 새 클라이언트 생성 |
| `put-get` | Put, Get 순차 테스트 |
| `all` | Put, Get, Delete 순차 테스트 |
| `full` | 모든 테스트를 순서대로 |
| `upload` | AWS 상위 API 업로드 테스트 |
| `download` | AWS 상위 API 다운로드 테스트 |
| `multipart-upload` | 멀티파트 업로드 테스트 |
| `multipart-upload-v2` | 멀티파트 업로드·다운로드 테스트 |
| `multi-upload` | 같은 객체 동시 업로드 테스트 |
| `multi-delete` | 단일 버킷 DeleteObject 테스트 |
| `duplicate` | 중복 업로드 테스트 |
| `range-read` | 객체 하나를 Range로 순차 읽기 |
| `range-copy` | 원본을 Range로 읽어 멀티파트로 업로드 |
| `directory-download` | 폴더 다운로드 테스트 |
| `file-list` | 파일 목록(--path)을 읽어 다운로드 테스트 |
| `io` | 폴더를 올렸다 내려받아 md5로 비교 |
| `put-tag` | 태그를 붙여 업로드 |
| `find-tag` | put-tag로 올린 태그 조회 |
| `compare` | 원본·대상 버킷의 객체가 같은지 비교 |
| `list-object` | ListObjects 테스트 |
| `used-size` | 버킷 UsedSize 확인 |
| `lifecycle` | 수명 주기 만료 기한 확인 |
| `access-ips` | IP 접근 제어 테스트 |
| `replication` | 복제 테스트 |
| `mover` | ifsMover용 테스트 |
| `aws` | AWS 다중 테스트 |
| `multi-system-list` | 다중 시스템 목록 테스트 |
| `multi-system-upload` | 다중 시스템 업로드 테스트 |
| `multi-system-up-down` | 다중 시스템 업로드·다운로드 테스트 |
| `multi-system-all` | 다중 시스템 업로드·다운로드·삭제 테스트 |

#### `ps3 local`: 로컬 파일시스템 테스트

| 명령 | 설명 |
| --- | --- |
| `prepare` | Prepare |
| `put` | Put |
| `get` | 랜덤 Get |
| `get-v2` | 순차 Get |
| `put-get` | Put, Get |
| `delete` | Delete |
| `multipart-prepare` | 멀티파트 Prepare |
| `multipart-put` | 멀티파트 Put |
| `multipart-get` | 멀티파트 랜덤 Get |
| `multipart-get-v2` | 멀티파트 순차 Get |
| `multipart-put-get` | 멀티파트 Put, Get |

#### `ps3 controller`·`ps3 worker`·`ps3 completion`

| 명령 | 설명 |
| --- | --- |
| `controller [prepare\|put\|get\|delete\|mix]` | Worker에 테스트를 보내고 결과를 모은다. 테스트를 고르지 않으면 설정 파일의 테스트를 돌린다 |
| `worker` | Worker HTTP 서버 실행 |
| `completion <bash\|zsh\|fish\|powershell\|elvish>` | 셸 자동완성 스크립트 출력 |

## 이력과 회귀 테스트

TESTCore(.NET)를 Rust로 옮겨 `v1.0.0`에서 이식을 마쳤고, 2026-12-05부터 TESTCore와 별개로 개발한다(TESTCore와의 CLI·출력 호환은 더 이상 지키지 않는다). 이식할 때 .NET으로 수집한 기준 출력은 `tests/regression/`의 회귀 테스트로 남아 있다([tests/regression/README.md](tests/regression/README.md)). 모듈별 설계와 동작 규칙은 다음 문서에 있다.

-   [CLI·디스패처](docs/design/cli-dispatch.md)
-   [S3 클라이언트](docs/design/s3-client.md)
-   [테스트 시나리오](docs/design/scenarios.md)
-   [분산 실행](docs/design/distributed.md)

## 알려진 이슈 (원본 동작을 그대로 옮긴 것)

-   `[Jenkins]` 섹션의 DB 포트는 현재 `Port` 키로 읽히고 `JenkinsPort` 키가 Jenkins 포트가 아닌 DB 포트로 전달된다(원본 `ReadJenkinsConfig`, Rust는 `crates/config/src/config.rs`의 `jenkins_config`). Jenkins 연동 사용 시 값 확인이 필요하다.
-   `sample.ini`의 `[Third User]` 섹션은 현재 코드에서 읽지 않는다.

## 참고 문서

-   [DISTRIBUTED.md](DISTRIBUTED.md): Controller·Worker 분산 부하 테스트
-   [docs/operations.md](docs/operations.md): 빌드·배포, 릴리스, 기준 출력 갱신, 성능 측정
-   [docs/perf/](docs/perf/2026-10-08-ksan.md): 이식 당시 TESTCore와의 성능 비교 결과(기록)
-   [RUST_MIGRATION.md](RUST_MIGRATION.md): 이식 당시의 전환 계획과 단계(기록)
