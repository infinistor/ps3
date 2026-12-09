# TODO

2026-12-09 Linux 장비(192.168.11.156, `v1.0.1_131_95f42e7`) 전체 스모크 테스트에서 찾은 문제. 고칠 때마다 항목을 지우고, 동작을 바꾸면 회귀 기준 출력을 갱신한다.

## 시나리오 오류

-   [ ] **`test find-tag` 빈 버킷**: 객체가 하나도 없으면 `System.ArgumentNullException: Value cannot be null. (Parameter 'source')`로 끝난다(원본 특이점, `crates/scenarios/src/find_tag.rs` 모듈 주석). 0건으로 정상 종료할지 결정 필요.
-   [ ] **`bucket clear-current`**: 빈 버킷이면 `System.NullReferenceException`을 `ERROR`로 남긴다. 이식 때 원본 동작대로 둔 것(`crates/scenarios/src/clear.rs` 모듈 주석). 빈 버킷은 정상 종료로 바꿀지 결정 필요.
-   [ ] **`test get-v3`**: 같은 버킷에 `test prepare-dir`이 만든 디렉터리 객체(`.../dir/_00000/`, 크기 0)를 읽어 `FileSize does not match!(64000 != 0)`. 테스트 순서 문제인지 시나리오가 디렉터리 객체를 걸러야 하는지 확인 필요.

## 명령 오류

-   [ ] **`bucket replication put`**: 도움말 예제 형식(`"DeleteMarkerReplication": {"Status": {"Value": ...}}`)을 읽지 못하고 `JsonException`. 문자열로 줘도 `NullReferenceException`.
-   [ ] **버킷 필터 태그 2개**: `crates/cli/src/dispatch/bucket_config/filter.rs`의 `tags.len() > 2` 조건 때문에 태그가 정확히 2개면 And 조건이 되지 않고 두 번째 태그가 빠진다.
-   [ ] **`bucket tag-index get`·`delete` 종료 코드**: 오류가 나도 `ERROR`만 남기고 종료 코드 0(`crates/cli/src/dispatch/ksan.rs` 모듈 주석). put·search는 -1.
-   [ ] **`bucket tag-search` 날짜 형식**: `yyyy-mm-dd HH:MM:ss`로 분과 월이 뒤바뀌어 출력된다(`crates/cli/src/dispatch/ksan.rs` 모듈 주석).
-   [ ] **`bucket lock put`**: `--md5sum` 없이는 서버가 거부한다. 자동으로 Content-MD5를 붙일지, 도움말에 필수로 적을지 결정 필요.

## 서버 쪽(ps3 수정 대상 아님, 참고)

KSAN 서버(192.168.11.156:7070)에서 실패했지만 서버 미지원·권한 문제로 보이는 것.

-   `bucket list-directory`, `bucket policy put`, `object retention put`: `Forbidden`
-   `bucket acl put`(canned ACL): `Your request is missing a required header.`
-   `bucket lifecycle put`: KSAN은 규칙마다 `Filter`가 있어야 하고 `Expiration`에 `Days`와 `ExpiredObjectDeleteMarker`를 함께 쓰면 거부한다(AWS 규격과 같음). 도움말 예제(`Filter: null`)는 이 서버에서 실패하므로 예제에 `"Filter": {"Prefix": ""}`를 넣을지 결정 필요.
-   `bucket analytics put`: `InternalServerError`, `analytics list`: `Error Code OK`
-   `object change-storage-class`: `403 Forbidden, ErrorCode : InvalidAccessKeyId`
-   `test used-size`: MySQL 접속 필요(테스트 환경에 없음)
