# TODO

2026-12-09 Linux 장비(192.168.11.156, `v1.0.1_131_95f42e7`) 전체 스모크 테스트에서 찾은 문제. 고칠 때마다 항목을 지우고, 동작을 바꾸면 회귀 기준 출력을 갱신한다.

## 우선 처리

-   [ ] **`local delete`: 파일이 없으면 무한 반복**
    -   `local delete`를 `local prepare`/`put` 없이(또는 이미 지운 뒤) 실행하면 `Thread N: File not found - .../TH_000/00000/FILE_00000`을 같은 파일에 대해 끝없이 찍는다.
    -   3분 만에 `/var/log/ps3` 로그가 11GB가 됐다. 없는 파일은 한 번 기록하고 다음 파일로 넘어가거나 스레드를 끝내야 한다.
    -   위치: `crates/clients/src/local.rs`의 `not_found()`를 부르는 delete 루프.
-   [ ] **`test delete-version`: 비정상 종료**
    -   버전 관리 버킷에서 `test delete-version -b <버킷> --thread 2 --count 10 --size 4K`가 `ListVersions Delete Test Start` 직후 `Unhandled exception. System.NullReferenceException`으로 죽는다.
-   [ ] **`test head`: `--times`를 무시**
    -   `--times 5`(config `Times = 5`)를 줘도 끝나지 않고 계속 돌았다(180초 제한으로 강제 종료). 다른 시간 기반 시나리오(put, get, mix 등)는 `--times`대로 끝났다.
    -   위치: `crates/scenarios/src/up_down.rs`의 `head()`.

## 시나리오 오류

-   [ ] **`test multi-delete`**: `test multi-delete ... --count 4 -k same.bin`에서 서버가 `The XML you provided was not well-formed or did not validate against our published schema.`로 거부한다. 요청 XML 확인 필요.
-   [ ] **`test find-tag`**: `--tag 1`처럼 `:`이 없는 값을 주면 `System.IndexOutOfRangeException`. 도움말 형식은 `tag1:value1`이므로 형식을 검사해 안내 메시지를 내야 한다.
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
-   `bucket lifecycle put`: 스모크 테스트 형식이 `not well-formed`로 거부됨
-   `bucket analytics put`: `InternalServerError`, `analytics list`: `Error Code OK`
-   `object change-storage-class`: `403 Forbidden, ErrorCode : InvalidAccessKeyId`
-   `test used-size`: MySQL 접속 필요(테스트 환경에 없음)
