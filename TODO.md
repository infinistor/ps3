# TODO

2026-12-09·10 Linux 장비(192.168.11.156) 스모크 테스트에서 찾은 문제. 2026-12-10 `v1.0.1_148_bbb4bdc`에서 요청을 캡처하고 같은 요청을 직접 서명해 보내 원인을 가렸다. 고칠 때마다 항목을 지우고, 동작을 바꾸면 회귀 기준 출력을 갱신한다.

## ps3 쪽(고칠지 결정 필요)

-   `--lock-mode` 값을 대소문자 구분해 비교한다(`crates/cli/src/dispatch/object/settings.rs`). 도움말은 `COMPLIANCE, GOVERNANCE`인데 코드는 `"Compliance"`·`"Governance"`만 알아본다. 그래서 안내대로 대문자를 주면 반대 모드가 된다.
    -   `object retention put --lock-mode GOVERNANCE` → COMPLIANCE로 보냄
    -   `bucket object-lock put --lock-mode COMPLIANCE` → GOVERNANCE로 보냄
-   `bucket acl put --acl <canned>`: `--acl` 값을 요청에 넣지 않아(원본 버그, `crates/cli/src/dispatch/acl/mod.rs`) 본문도 `x-amz-acl` 헤더도 없는 요청이 나가고 서버가 `MissingSecurityHeader`로 거부한다. `object acl put`은 `--acl`을 보낸다.
-   `bucket analytics list`: KSAN이 응답 루트를 `ListBucketAnalyticsConfigurationsResult`(복수)로 보내는데 규격은 `ListBucketAnalyticsConfigurationResult`다. Rust SDK가 해석에 실패해 `Error Code OK and Http Status Code OK`가 난다. 서버 쪽 차이지만 ps3에서 루트 이름을 받아 주게 할 수 있다.
-   도움말 예제 중 이 서버에서 그대로 쓰면 실패하는 것. 예제를 바꿀지 결정 필요.
    -   `bucket lifecycle put`: `Filter: null`. KSAN은 규칙마다 `Filter`가 있어야 한다(`"Filter": {"Prefix": ""}`).
    -   `bucket policy put`: `Allow` + `Principal: "*"` 공개 정책. KSAN은 공개 정책을 `AccessDenied`로 막는다.
    -   `bucket analytics put`: `Destination: null`. KSAN은 `DataExport`가 없는 설정에 500을 낸다.

## 서버·환경 쪽(ps3 수정 대상 아님, 참고)

-   `bucket list-directory`: `GET /?max-directory-buckets=`(ListDirectoryBuckets, S3 Express API)를 KSAN이 `Forbidden`으로 거부한다.
-   `bucket policy put`: 공개 정책(`Allow` + `Principal: "*"`)은 `AccessDenied`. 공개가 아닌 정책은 ps3로 put·get·status·delete가 모두 된다.
-   `bucket analytics put`: `StorageClassAnalysis`가 비어 있으면(`Destination` 없음) `InternalServerError`. `Destination`을 주면 put·get·delete가 된다.
-   `object change-storage-class`(KSAN `POST ?storagemove`): 직접 서명한 요청도 `403 InvalidAccessKeyId`. 이 사용자에게 권한이 없거나 서버 설정 문제로 보인다.
-   `test used-size`: MySQL 접속 필요(테스트 환경에 없음).
-   `object retention put`: 2026-12-09의 `Forbidden`은 다시 나지 않았다(2026-12-10에는 성공. 다만 위의 대소문자 문제로 모드가 바뀌어 나갔다).

## 남은 정리

-   `ps3-smoke-probe-l` 버킷: 2026-12-10 조사 중 `l.txt`가 위 대소문자 문제로 COMPLIANCE로 잠겼다. 2026-12-11 08:42:14Z(17:42 KST) 뒤에 객체 버전과 버킷을 지운다.
