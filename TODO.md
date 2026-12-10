# TODO

2026-12-09 Linux 장비(192.168.11.156, `v1.0.1_131_95f42e7`) 전체 스모크 테스트에서 찾은 문제. 고칠 때마다 항목을 지우고, 동작을 바꾸면 회귀 기준 출력을 갱신한다.

## 서버 쪽(ps3 수정 대상 아님, 참고)

KSAN 서버(192.168.11.156:7070)에서 실패했지만 서버 미지원·권한 문제로 보이는 것.

-   `bucket list-directory`, `bucket policy put`, `object retention put`: `Forbidden`
-   `bucket acl put`(canned ACL): `Your request is missing a required header.`
-   `bucket lifecycle put`: KSAN은 규칙마다 `Filter`가 있어야 하고 `Expiration`에 `Days`와 `ExpiredObjectDeleteMarker`를 함께 쓰면 거부한다(AWS 규격과 같음). 도움말 예제(`Filter: null`)는 이 서버에서 실패하므로 예제에 `"Filter": {"Prefix": ""}`를 넣을지 결정 필요.
-   `bucket analytics put`: `InternalServerError`, `analytics list`: `Error Code OK`
-   `object change-storage-class`: `403 Forbidden, ErrorCode : InvalidAccessKeyId`
-   `test used-size`: MySQL 접속 필요(테스트 환경에 없음)
-   `bucket replication put`(2026-12-10, `v1.0.1_145_6800a64`): 서버가 `Conflicting values provided in HTTP headers and query parameters.`로 거부한다. 실제 원인은 ps3 쪽이다. KSAN은 규칙에 `<Filter>`가 없으면 이 메시지로 거부하는데(직접 서명한 요청으로 확인: `<Filter><Prefix></Prefix></Filter>`를 넣으면 200), ps3는 원본처럼 JSON의 `Filter`를 읽고 버려 항상 `Filter` 없이 보낸다. 고칠지는 결정 대기.
