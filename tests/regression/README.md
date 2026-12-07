# 회귀 테스트

기록해 둔 기준 출력과 실제 동작을 비교한다. 기준 출력은 이식할 때 TESTCore(.NET, `v1.1.0`)로 수집한 것이고, 이후 의도한 동작 변경은 이 저장소의 실행 결과로 다시 만든다. 테스트를 돌릴 때 .NET은 필요 없다.

-   `baseline/`: 기준 출력. 콘솔 출력은 UTF-8로 저장하고, 로그 줄(`INFO `, `ERROR` 등)은 필요할 때만 남긴다.
    -   `version.txt`·`help.txt`: `--version`·`--help` 출력(옵션 파서 비교용)
    -   `ini/*.json`: `ini/*.ini`를 INI 파서로 읽은 결과
    -   `config/*.json`: `config/*.ini`를 읽은 설정을 JSON으로 바꾼 것. 사용자 섹션을 지정한 경우 `<픽스처>.user-<이름>.json`. 로드에 실패한 입력은 `null`이다. `Default.FilePath`가 비어 있으면 현재 디렉터리를 쓰므로 `<CWD>`로 바꿔 저장했다.
    -   `checksum/`·`sign/`·`uri/`·`json/`·`stats/`: 체크섬, SigV4 서명, URI 해석, JSON 직렬화, 통계 출력
    -   `s3/`·`ksan/`·`updown/`·`local/`·`multisystem/`: 로컬 캡처 서버로 기록한 S3 요청(요청 줄·헤더·본문)과 결과
    -   `portal/`·`mover/`·`zeromq/`: 클라이언트가 로컬 서버에 보낸 요청, 결과(반환값·예외 형식과 메시지), 로그. `variants`가 있는 사례는 응답 본문만 바꿔가며 JSON 읽기 경계를 비교한다.
    -   `cli/options.json`·`cli/help.txt`·`cli/usage.json`·`cli/parse.json`: 옵션 표, 옵션 설명, 사용법 문자열, 파싱 결과(`cli/parse-cases.json` 사례별)
    -   `distributed/`: 분산 계약 JSON(`contracts.json`)과 Controller 결과 기록기 출력(`writer.json`)
    -   `cli-run/`: 실행 파일을 자식 프로세스로 실행해 정규화한 표준 출력·오류, 종료 코드, 서버가 받은 요청(절차는 `docs/design/cli-dispatch.md`). `top.json`·`help.json`·`bare.json`은 자동 사례, 하위 디렉터리는 `cli/run/`의 같은 경로 사례.
-   `config/`, `ini/`, `portal/`, `mover/`, `zeromq/` 등: 위 기준 출력을 만드는 입력 사례와 픽스처. 줄 끝과 BOM을 그대로 보관하도록 `.gitattributes`에서 `-text`로 지정했다.
-   테스트 파일(`*.rs`)은 해당 크레이트의 `Cargo.toml`에 `[[test]]`로 등록한다.

## 기준 출력 갱신

동작을 의도해서 바꿨을 때만 기준 출력을 다시 만들고, 바뀐 기준 출력의 diff를 검토해 의도한 변경만 들어갔는지 확인한 뒤 함께 커밋한다.

-   명령행 실행 사례: `cargo test -p testrust-cli --test regression_cli_run -- --ignored generate` (`CLI_RUN_FILTER`에 이름 일부를 주면 그 사례만 다시 만든다)
-   그 밖의 기준 출력은 생성기가 없으므로 해당 JSON을 직접 고친다.
