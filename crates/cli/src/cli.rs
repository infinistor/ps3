//! 명령 체계: `ps3 <분류> [<하위 분류>] <명령> [옵션]`.
//!
//! 명령 트리([`TREE`])와 옵션 표([`ARGS`])로 clap 명령을 만들고, 파싱 결과를 [`CommandOptions`]로 바꾼다.
//! 실행은 기존 디스패처가 `CommandOptions.menu`로 고른다. 셸 자동완성(`ps3 completion bash`)도 같은 트리로 만든다.

use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgAction, ArgMatches, Command, ValueHint};
use clap_complete::Shell;

use crate::dispatch;
use crate::menu::MenuList;
use crate::options::CommandOptions;
use crate::user::UserAction;

/// 파싱 결과.
#[derive(Debug)]
pub enum Invocation {
    /// S3·로컬 명령 실행(`options.menu`가 정해져 있다).
    Run(CommandOptions),
    /// 분산 테스트 Worker HTTP 서버.
    Worker(CommandOptions),
    /// 분산 테스트 Controller. `options.menu`가 `None`이면 설정 파일의 테스트 목록을 돌린다.
    Controller(CommandOptions),
    /// config.ini 사용자 관리. 설정 파일은 `--config`로 준 경로(없으면 `None`).
    User(UserAction, Option<String>),
    /// 셸 자동완성 스크립트 출력.
    Completion(Shell),
    /// 버전 출력.
    Version,
    /// 명령 없이 공통 옵션만 받았다: 전체 도움말 출력.
    Help,
}

// ---------------------------------------------------------------------------------------------
// 옵션 표
// ---------------------------------------------------------------------------------------------

type O = CommandOptions;

/// 옵션 값의 형식과 `CommandOptions`에 넣는 방법.
#[derive(Clone, Copy)]
enum Kind {
    /// 값 없는 스위치.
    Flag(fn(&mut O)),
    /// 문자열.
    Text(fn(&mut O, String)),
    /// 정수.
    Int(fn(&mut O, i32)),
    /// 크기(`4K`, `10M`, `1G` 등).
    Size(fn(&mut O, i64)),
    /// `true`/`false`.
    Bool(fn(&mut O, bool)),
    /// 정해진 값 가운데 하나(대소문자 무시).
    Choice(&'static [&'static str], fn(&mut O, String)),
    /// 쉼표로 나눈 크기 목록. 여러 번 주면 이어 붙인다.
    SizeList(fn(&mut O, i64)),
}

struct ArgDef {
    name: &'static str,
    short: Option<char>,
    value_name: &'static str,
    hint: ValueHint,
    help: &'static str,
    kind: Kind,
}

const fn flag(name: &'static str, help: &'static str, set: fn(&mut O)) -> ArgDef {
    ArgDef {
        name,
        short: None,
        value_name: "",
        hint: ValueHint::Unknown,
        help,
        kind: Kind::Flag(set),
    }
}

const fn text(
    name: &'static str,
    value_name: &'static str,
    help: &'static str,
    set: fn(&mut O, String),
) -> ArgDef {
    ArgDef {
        name,
        short: None,
        value_name,
        hint: ValueHint::Other,
        help,
        kind: Kind::Text(set),
    }
}

const fn int(name: &'static str, help: &'static str, set: fn(&mut O, i32)) -> ArgDef {
    ArgDef {
        name,
        short: None,
        value_name: "N",
        hint: ValueHint::Other,
        help,
        kind: Kind::Int(set),
    }
}

const fn size(name: &'static str, help: &'static str, set: fn(&mut O, i64)) -> ArgDef {
    ArgDef {
        name,
        short: None,
        value_name: "SIZE",
        hint: ValueHint::Other,
        help,
        kind: Kind::Size(set),
    }
}

const fn boolean(name: &'static str, help: &'static str, set: fn(&mut O, bool)) -> ArgDef {
    ArgDef {
        name,
        short: None,
        value_name: "BOOL",
        hint: ValueHint::Other,
        help,
        kind: Kind::Bool(set),
    }
}

impl ArgDef {
    const fn short(mut self, short: char) -> Self {
        self.short = Some(short);
        self
    }

    const fn hint(mut self, hint: ValueHint) -> Self {
        self.hint = hint;
        self
    }
}

const CHECKSUM_TYPES: &[&str] = &["CRC32", "CRC32C", "CRC64NVME", "SHA1", "SHA256", "NONE"];

/// 체크섬 알고리즘 이름(대문자)을 고른다. 값은 clap이 [`CHECKSUM_TYPES`]로 이미 확인했다.
fn set_checksum_type(o: &mut O, value: String) {
    o.checksum_type = ps3_s3::ChecksumAlgorithm::from_name(&value.trim().to_uppercase());
}

const FILE: ValueHint = ValueHint::FilePath;
const PATH: ValueHint = ValueHint::AnyPath;
const DIR: ValueHint = ValueHint::DirPath;

/// 모든 옵션. 명령마다 이 가운데 필요한 것만 붙인다([`Leaf::args`]).
#[rustfmt::skip]
static ARGS: &[ArgDef] = &[
    // 공통(모든 명령)
    text("config", "PATH", "설정 파일 경로 [기본: ./config.ini, 없으면 /etc/ps3/config.ini]", |o, v| o.config_path = Some(v)).short('c').hint(FILE),
    text("user", "NAME", "config.ini의 이 사용자를 MainUser로 쓴다", |o, v| o.user_name = Some(v)),
    text("url", "URL", "MainUser의 URL을 바꾼다", |o, v| o.url = Some(v)).hint(ValueHint::Url),
    text("access-key", "KEY", "MainUser의 Access Key를 바꾼다", |o, v| o.access_key = Some(v)),
    text("secret-key", "KEY", "MainUser의 Secret Key를 바꾼다", |o, v| o.secret_key = Some(v)),
    flag("admin", "관리자 모드", |o| o.admin = true),
    flag("debug", "디버그 로그 출력", |o| o.debug = true),
    // 버킷·객체
    text("bucket", "NAME", "버킷 이름 [기본: config.ini의 BucketName]", |o, v| o.bucket_name = Some(v)).short('b'),
    text("key", "KEY", "객체 이름", |o, v| o.key = Some(v)).short('k'),
    text("version-id", "ID", "객체 버전 ID", |o, v| o.version_id = Some(v)),
    text("source", "NAME", "원본 버킷 이름", |o, v| o.source = Some(v)),
    text("source-key", "KEY", "원본 객체 이름", |o, v| o.source_key = Some(v)),
    text("target", "NAME", "대상 이름", |o, v| o.target = Some(v)),
    text("file", "PATH", "파일 경로", |o, v| o.file_path = Some(v)).short('f').hint(PATH),
    text("path", "PATH", "경로", |o, v| o.path = Some(v)).short('p').hint(PATH),
    text("acl", "ACL", "Canned ACL (private, public-read, public-read-write, authenticated-read, ...)", |o, v| o.str_acl = Some(v)),
    text("ownership", "VALUE", "BucketOwnerEnforced, BucketOwnerPreferred, ObjectWriter", |o, v| o.ownership = Some(v)),
    text("versioning", "STATE", "Enabled, Suspended, Off", |o, v| o.versioning = Some(v)),
    text("storage-class", "CLASS", "스토리지 클래스 (STANDARD, GLACIER, ...)", |o, v| o.storage_class = Some(v)),
    text("id", "ID", "설정 ID", |o, v| o.id = Some(v)),
    text("prefix", "PREFIX", "객체 이름 접두어", |o, v| o.prefix = Some(v)),
    text("suffix", "SUFFIX", "객체 이름 접미어", |o, v| o.suffix = Some(v)),
    text("delimiter", "CHAR", "구분자", |o, v| o.delimiter = Some(v)),
    text("marker", "MARKER", "목록 시작 위치(Marker)", |o, v| o.darker = Some(v)),
    text("continuation-token", "TOKEN", "목록 이어받기 토큰", |o, v| o.continuation_token = Some(v)),
    int("max-keys", "한 번에 받을 최대 목록 수 [기본: 1000]", |o, v| o.max_keys = v),
    flag("all", "목록을 끝까지 모두 받는다", |o| o.all = true),
    boolean("print", "결과 출력 여부 [기본: true]", |o, v| o.print = v),
    text("upload-id", "ID", "멀티파트 업로드 ID", |o, v| o.upload_id = Some(v)),
    int("part-number", "파트 번호", |o, v| o.part_number = v),
    size("part-size", "파트 크기 [기본: 10M]", |o, v| o.part_size = v),
    size("start-byte", "시작 위치(바이트)", |o, v| o.start_byte = v),
    size("end-byte", "끝 위치(바이트)", |o, v| o.end_byte = v),
    int("days", "일 수", |o, v| o.days = v),
    int("years", "년 수", |o, v| o.years = v),
    text("date", "DATE", "날짜", |o, v| o.date = Some(v)),
    text("body", "TEXT", "객체 내용", |o, v| o.body = Some(v)),
    text("tag", "TAG", "태그", |o, v| o.tags = Some(v)),
    text("tag-set", "PATH", "태그 파일 (JSON, object tagging put과 같은 형식)", |o, v| o.tags = Some(v)).hint(FILE),
    text("lock-mode", "MODE", "COMPLIANCE, GOVERNANCE", |o, v| o.lock_mode = Some(v)),
    flag("lock-enable", "Object Lock 사용", |o| o.flag = true),
    text("encryption-key", "KEY", "SSE-C 암호화 키", |o, v| o.encryption_key = Some(v)),
    flag("bypass", "Governance 보존 무시(강제 삭제)", |o| o.bypass = Some(true)),
    flag("quiet", "삭제에 실패한 목록만 받는다", |o| o.flag = true),
    flag("checksum", "체크섬 모드", |o| o.checksum = true),
    ArgDef { name: "checksum-type", short: None, value_name: "TYPE", hint: ValueHint::Other, help: "체크섬 알고리즘", kind: Kind::Choice(CHECKSUM_TYPES, set_checksum_type) },
    flag("md5sum", "MD5를 계산해 보내고 ETag와 비교한다", |o| o.md5sum = true),
    flag("delete-bucket", "객체를 지운 뒤 버킷도 삭제한다", |o| o.flag = true),
    flag("delete-buckets", "객체를 지운 뒤 버킷도 삭제한다", |o| o.flag = true),
    // S3backend
    text("service-type", "TYPE", "서비스 종류 (Replication, Lifecycle, Logging)", |o, v| o.service_type = Some(v)),
    text("address", "IP", "서비스 주소", |o, v| o.address = Some(v)),
    int("port", "서비스 포트 [기본: 5555]", |o, v| o.port = v),
    // 성능·기능 테스트
    int("thread", "스레드 수", |o, v| o.thread = v.max(1)),
    int("count", "스레드당 파일 수", |o, v| o.count = v.max(1)),
    size("size", "파일 크기 (예: 4K, 10M)", |o, v| o.file_size = v),
    int("times", "테스트 시간(초)", |o, v| o.times = v),
    int("start", "시작 번호", |o, v| o.start_count = v.max(0)),
    text("thread-prefix", "PREFIX", "스레드 접두어", |o, v| o.thread_prefix = Some(v)),
    int("bucket-type", "버킷 생성 방식 (0: 설정 없음, 1: 단일 버킷, 2: 스레드당 버킷, 3: 날짜별 폴더, 4: Prefix, 5: 현재 시각)", |o, v| o.bucket_type = ps3_config::EnumBucketTypes::from_int(v)),
    flag("check", "파일 내용을 확인한다(이미 있으면 건너뜀)", |o| o.check = true),
    flag("not-empty", "업로드할 내용을 매번 새로 만든다", |o| o.random = true),
    flag("multipart", "멀티파트로 업로드한다", |o| o.multipart = true),
    flag("bulk", "1000개씩 묶어서 삭제한다", |o| o.bulk = true),
    flag("use-chunk-encoding", "Chunk Encoding을 쓴다", |o| o.use_chunk_encoding = true),
    int("read", "읽기 비율", |o, v| o.read = v).short('r'),
    int("write", "쓰기 비율", |o, v| o.write = v).short('w'),
    int("delete", "삭제 비율", |o, v| o.delete = v).short('d'),
    text("save", "PATH", "결과 저장 경로", |o, v| o.save = Some(v)).short('s').hint(PATH),
    text("target-path", "DIR", "로컬 테스트 대상 경로", |o, v| o.target_path = Some(v)).hint(DIR),
    ArgDef { name: "range-list", short: None, value_name: "SIZES", hint: ValueHint::Other, help: "Range 크기 목록 (예: 8K,2M)", kind: Kind::SizeList(|o, v| o.range_list.push(v)) },
    boolean("flag", "true면 목록을 출력한다", |o, v| o.flag = v),
    flag("main-only", "MainUser로만 비교한다(기본은 AltUser로 대상 버킷을 읽는다)", |o| o.another = false),
];

/// 모든 명령에 붙는 공통 옵션.
const GLOBAL: &[&str] = &[
    "config",
    "user",
    "url",
    "access-key",
    "secret-key",
    "admin",
    "debug",
];

fn find_arg(name: &str) -> &'static ArgDef {
    ARGS.iter()
        .find(|def| def.name == name)
        .unwrap_or_else(|| panic!("옵션 표에 없는 이름: {name}"))
}

// ---------------------------------------------------------------------------------------------
// 명령 트리
// ---------------------------------------------------------------------------------------------

/// 명령 트리의 마디.
pub enum Node {
    Group {
        name: &'static str,
        about: &'static str,
        children: &'static [Node],
    },
    Leaf(Leaf),
}

/// 실행할 명령 하나.
pub struct Leaf {
    pub name: &'static str,
    pub about: &'static str,
    pub menu: MenuList,
    /// 옵션 이름 묶음. 이름 끝의 `!`는 필수 옵션이다.
    pub args: &'static [&'static [&'static str]],
    /// 옵션을 적용하기 전에 정할 값.
    pub preset: Option<fn(&mut O)>,
}

const fn group(name: &'static str, about: &'static str, children: &'static [Node]) -> Node {
    Node::Group {
        name,
        about,
        children,
    }
}

const fn leaf(
    name: &'static str,
    about: &'static str,
    menu: MenuList,
    args: &'static [&'static [&'static str]],
) -> Node {
    Node::Leaf(Leaf {
        name,
        about,
        menu,
        args,
        preset: None,
    })
}

const fn leaf_with(
    name: &'static str,
    about: &'static str,
    menu: MenuList,
    args: &'static [&'static [&'static str]],
    preset: fn(&mut O),
) -> Node {
    Node::Leaf(Leaf {
        name,
        about,
        menu,
        args,
        preset: Some(preset),
    })
}

const B: &[&str] = &["bucket"];
const BK: &[&str] = &["bucket", "key!"];
const BKV: &[&str] = &["bucket", "key!", "version-id"];
const BF: &[&str] = &["bucket", "file!"];
const BID: &[&str] = &["bucket", "id!"];
const PRINT: &[&str] = &["print"];
const LIST: &[&str] = &["max-keys", "all", "print"];
/// 성능·기능 테스트의 공통 옵션(설정 파일 값을 덮어쓴다).
const LOAD: &[&str] = &[
    "bucket",
    "thread",
    "count",
    "size",
    "times",
    "prefix",
    "thread-prefix",
    "path",
    "start",
    "check",
    "not-empty",
    "multipart",
    "part-size",
    "bucket-type",
    "checksum",
    "checksum-type",
    "md5sum",
    "use-chunk-encoding",
    "bulk",
    "read",
    "write",
    "delete",
    "save",
];
/// 로컬 파일시스템 테스트의 공통 옵션.
const LOCAL: &[&str] = &[
    "target-path",
    "thread",
    "count",
    "size",
    "times",
    "prefix",
    "path",
    "start",
    "check",
    "part-size",
    "bucket-type",
    "md5sum",
    "save",
];

use MenuList as M;

/// `ps3`의 명령 트리(worker·controller·completion·version은 [`build`]에서 따로 붙인다).
#[rustfmt::skip]
pub static TREE: &[Node] = &[
    group("bucket", "버킷 명령", &[
        leaf("list", "버킷 목록 조회", M::ListBuckets, &[&["prefix", "continuation-token", "max-keys"], PRINT]),
        leaf("list-directory", "디렉터리 버킷 목록 조회", M::ListDirectoryBuckets, &[&["continuation-token", "max-keys"], PRINT]),
        leaf("create", "버킷 생성", M::CreateBucket, &[&["bucket", "acl", "ownership", "lock-enable"], PRINT]),
        leaf("delete", "버킷 삭제", M::DeleteBucket, &[B, PRINT]),
        leaf("head", "버킷 정보 조회", M::HeadBucket, &[B, PRINT]),
        leaf("location", "버킷 리전 조회", M::GetBucketLocation, &[B, PRINT]),
        leaf("clear", "버킷의 모든 객체 삭제", M::BucketClear, &[&["bucket", "prefix", "suffix", "max-keys", "delete-bucket"]]),
        leaf("clear-current", "버킷의 모든 현재 버전 객체 삭제", M::CurrentClear, &[&["bucket", "thread"]]),
        leaf("clear-noncurrent", "버킷의 모든 이전 버전 객체 삭제", M::NoncurrentClear, &[&["bucket", "thread"]]),
        leaf("clear-markers", "버킷의 모든 Delete Marker 삭제", M::MarkerClear, &[&["bucket", "thread"]]),
        leaf("clear-all", "사용자의 모든 버킷에서 객체 삭제", M::Clear, &[&["thread", "prefix", "max-keys", "delete-buckets"]]),
        group("versioning", "버저닝 설정", &[
            leaf("get", "버저닝 설정 조회", M::GetBucketVersioning, &[B, PRINT]),
            leaf("put", "버저닝 설정", M::PutBucketVersioning, &[&["bucket", "versioning!"], PRINT]),
        ]),
        group("ownership", "소유권 설정", &[
            leaf("get", "소유권 설정 조회", M::GetBucketOwnershipControls, &[B, PRINT]),
            leaf("put", "소유권 설정", M::PutBucketOwnershipControls, &[&["bucket", "ownership!"], PRINT]),
            leaf("delete", "소유권 설정 삭제", M::DeleteBucketOwnershipControls, &[B, PRINT]),
        ]),
        group("acl", "권한 설정", &[
            leaf("get", "권한 조회", M::GetBucketAcl, &[B, PRINT]),
            leaf("put", "권한 설정 (--acl 또는 --file)", M::PutBucketAcl, &[&["bucket", "acl", "file"], PRINT]),
        ]),
        group("analytics", "분석 설정", &[
            leaf("get", "분석 설정 조회", M::GetBucketAnalytics, &[BID, PRINT]),
            leaf("put", "분석 설정", M::PutBucketAnalytics, &[BF, PRINT]),
            leaf("delete", "분석 설정 삭제", M::DeleteBucketAnalytics, &[BID, PRINT]),
            leaf("list", "분석 설정 목록 조회", M::ListBucketAnalytics, &[B, PRINT]),
        ]),
        group("cors", "CORS 설정", &[
            leaf("get", "CORS 설정 조회", M::GetBucketCors, &[B, PRINT]),
            leaf("put", "CORS 설정", M::PutBucketCors, &[BF, PRINT]),
            leaf("delete", "CORS 설정 삭제", M::DeleteBucketCors, &[B, PRINT]),
        ]),
        group("encryption", "기본 암호화 설정", &[
            leaf("get", "암호화 설정 조회", M::GetBucketEncryption, &[B, PRINT]),
            leaf("put", "암호화 설정", M::PutBucketEncryption, &[BF, PRINT]),
            leaf("delete", "암호화 설정 삭제", M::DeleteBucketEncryption, &[B, PRINT]),
            leaf_with("enable-sse-s3", "SSE-S3 기본 암호화 켜기", M::Encryption, &[B], |o| o.flag = true),
            leaf_with("disable-sse-s3", "SSE-S3 기본 암호화 끄기", M::Encryption, &[B], |o| o.flag = false),
        ]),
        group("inventory", "인벤토리 설정", &[
            leaf("get", "인벤토리 설정 조회", M::GetBucketInventory, &[BID, PRINT]),
            leaf("put", "인벤토리 설정", M::PutBucketInventory, &[&["bucket", "id!", "file!"], PRINT]),
            leaf("delete", "인벤토리 설정 삭제", M::DeleteBucketInventory, &[BID, PRINT]),
            leaf("list", "인벤토리 설정 목록 조회", M::ListBucketInventory, &[B, PRINT]),
        ]),
        group("lifecycle", "수명 주기 설정", &[
            leaf("get", "수명 주기 설정 조회", M::GetBucketLifecycle, &[B, PRINT]),
            leaf("put", "수명 주기 설정", M::PutBucketLifecycle, &[BF, PRINT]),
            leaf("delete", "수명 주기 설정 삭제", M::DeleteBucketLifecycle, &[B, PRINT]),
        ]),
        group("logging", "로그 설정", &[
            leaf("get", "로그 설정 조회", M::GetBucketLogging, &[B, PRINT]),
            leaf("put", "로그 설정", M::PutBucketLogging, &[BF, PRINT]),
        ]),
        group("metrics", "메트릭 설정", &[
            leaf("get", "메트릭 설정 조회", M::GetBucketMetrics, &[BID, PRINT]),
            leaf("put", "메트릭 설정", M::PutBucketMetrics, &[BF, PRINT]),
            leaf("delete", "메트릭 설정 삭제", M::DeleteBucketMetrics, &[BID, PRINT]),
            leaf("list", "메트릭 설정 목록 조회", M::ListBucketMetrics, &[B, PRINT]),
        ]),
        group("notification", "알림 설정", &[
            leaf("get", "알림 설정 조회", M::GetBucketNotification, &[B, PRINT]),
            leaf("put", "알림 설정", M::PutBucketNotification, &[BF, PRINT]),
        ]),
        group("policy", "버킷 정책", &[
            leaf("get", "정책 조회", M::GetBucketPolicy, &[B, PRINT]),
            leaf("put", "정책 설정", M::PutBucketPolicy, &[BF, PRINT]),
            leaf("delete", "정책 삭제", M::DeleteBucketPolicy, &[B, PRINT]),
            leaf("status", "정책 상태 조회", M::GetBucketPolicyStatus, &[B, PRINT]),
        ]),
        group("public-access-block", "Public Access Block 설정", &[
            leaf("get", "Public Access Block 조회", M::GetPublicAccessBlock, &[B, PRINT]),
            leaf("put", "Public Access Block 설정", M::PutPublicAccessBlock, &[BF, PRINT]),
            leaf("delete", "Public Access Block 삭제", M::DeletePublicAccessBlock, &[B, PRINT]),
        ]),
        group("replication", "복제 설정", &[
            leaf("get", "복제 설정 조회", M::GetBucketReplication, &[B, PRINT]),
            leaf("put", "복제 설정 (--target: 대상 버킷)", M::PutBucketReplication, &[BF, &["target"], PRINT]),
            leaf("delete", "복제 설정 삭제", M::DeleteBucketReplication, &[B, PRINT]),
        ]),
        group("tagging", "버킷 태그", &[
            leaf("get", "태그 조회", M::GetBucketTagging, &[B, PRINT]),
            leaf("put", "태그 설정", M::PutBucketTagging, &[BF, PRINT]),
            leaf("delete", "태그 삭제", M::DeleteBucketTagging, &[B, PRINT]),
        ]),
        group("website", "웹사이트 설정", &[
            leaf("get", "웹사이트 설정 조회", M::GetBucketWebsite, &[B, PRINT]),
            leaf("put", "웹사이트 설정", M::PutBucketWebsite, &[BF, PRINT]),
            leaf("delete", "웹사이트 설정 삭제", M::DeleteBucketWebsite, &[B, PRINT]),
        ]),
        group("object-lock", "Object Lock 설정", &[
            leaf("get", "Object Lock 설정 조회", M::GetObjectLock, &[B, PRINT]),
            leaf("put", "Object Lock 설정", M::PutObjectLock, &[&["bucket", "days", "years", "lock-mode"], PRINT]),
        ]),
        group("tag-index", "KSAN 태그 인덱스", &[
            leaf("get", "태그 인덱스 설정 조회", M::GetBucketTagIndex, &[&["bucket", "max-keys"], PRINT]),
            leaf("put", "태그 인덱스 설정", M::PutBucketTagIndex, &[B, PRINT]),
            leaf("delete", "태그 인덱스 설정 삭제", M::DeleteBucketTagIndex, &[B, PRINT]),
            leaf("search", "객체 태그로 목록 조회", M::ListBucketTagSearch, &[&["bucket", "tag!", "max-keys"], PRINT]),
        ]),
    ]),
    group("object", "객체 명령", &[
        leaf("list", "객체 목록 조회", M::ListObjects, &[&["bucket", "prefix", "suffix", "delimiter", "marker"], LIST]),
        leaf("list-v2", "객체 목록 조회(V2)", M::ListObjectsV2, &[&["bucket", "prefix", "suffix", "delimiter", "marker", "continuation-token"], LIST]),
        leaf("list-versions", "객체 버전 목록 조회", M::ListObjectVersions, &[&["bucket", "prefix", "suffix", "delimiter", "version-id", "marker"], LIST]),
        leaf("put", "객체 업로드", M::PutObject, &[BK, &["file", "body", "acl", "storage-class", "encryption-key", "tag-set", "lock-enable", "checksum", "checksum-type", "md5sum", "size"], PRINT]),
        leaf("put-dir", "폴더 업로드", M::PutObjects, &[BF, PRINT]),
        leaf("get", "객체 다운로드", M::GetObject, &[BKV, &["file", "encryption-key", "size", "start-byte", "end-byte", "checksum"], PRINT]),
        leaf("head", "객체 정보 조회", M::HeadObject, &[BKV, &["encryption-key", "checksum"], PRINT]),
        leaf("copy", "객체 복사", M::CopyObject, &[BK, &["source", "source-key!", "version-id"], PRINT]),
        leaf("delete", "객체 삭제", M::DeleteObject, &[BKV, &["bypass"], PRINT]),
        leaf("delete-many", "여러 객체 삭제 (--file: 삭제 목록 JSON)", M::DeleteObjects, &[BF, &["quiet", "bypass"], PRINT]),
        leaf("restore", "객체 복원", M::RestoreObject, &[BKV, &["days"], PRINT]),
        leaf("presign", "Presigned URL 생성(GET)", M::GetPresignedUrl, &[BK, &["days"], PRINT]),
        leaf("change-storage-class", "객체의 스토리지 클래스 변경", M::StorageMove, &[BKV, &["storage-class"], PRINT]),
        leaf("upload", "AWS 상위 API로 업로드", M::Upload, &[BF, &["key", "part-size"]]),
        leaf("download", "AWS 상위 API로 다운로드", M::Download, &[BKV, &["file!"]]),
        group("acl", "객체 권한", &[
            leaf("get", "권한 조회", M::GetObjectAcl, &[BKV, PRINT]),
            leaf("put", "권한 설정 (--acl 또는 --file)", M::PutObjectAcl, &[BK, &["acl", "file"], PRINT]),
        ]),
        group("tagging", "객체 태그", &[
            leaf("get", "태그 조회", M::GetObjectTagging, &[BKV, PRINT]),
            leaf("put", "태그 설정", M::PutObjectTagging, &[BK, &["file!"], PRINT]),
            leaf("delete", "태그 삭제", M::DeleteObjectTagging, &[BKV, &["bypass"], PRINT]),
        ]),
        group("legal-hold", "Legal Hold", &[
            leaf("get", "Legal Hold 조회", M::GetObjectLegalHold, &[BKV, PRINT]),
            leaf("put", "Legal Hold 설정(파일)", M::PutObjectLegalHold, &[BK, &["file!"], PRINT]),
            leaf("on", "Legal Hold 켜기", M::SetObjectLock, &[BKV]),
            leaf("off", "Legal Hold 끄기", M::DelObjectLock, &[BKV]),
        ]),
        group("retention", "객체 보존(Retention)", &[
            leaf("get", "보존 설정 조회", M::GetObjectRetention, &[BKV, PRINT]),
            leaf("put", "보존 설정", M::PutObjectRetention, &[BKV, &["date!", "lock-mode", "bypass"], PRINT]),
        ]),
    ]),
    group("multipart", "멀티파트 업로드 명령", &[
        leaf("create", "멀티파트 업로드 생성", M::CreateMultipartUpload, &[BK, PRINT]),
        leaf("upload-part", "파트 업로드", M::UploadPart, &[BK, &["upload-id!", "part-number!", "file!"], PRINT]),
        leaf("upload-part-copy", "파트 복사", M::UploadPartCopy, &[BK, &["source!", "source-key!", "upload-id!", "part-number!", "start-byte", "end-byte", "version-id"], PRINT]),
        leaf("complete", "멀티파트 업로드 완료 (--file: 파트 목록 JSON)", M::CompleteMultipartUpload, &[BK, &["upload-id!", "file!"], PRINT]),
        leaf("abort", "멀티파트 업로드 중단", M::AbortMultipartUpload, &[BK, &["upload-id!"], PRINT]),
        leaf("list", "멀티파트 업로드 목록 조회", M::ListMultipartUploads, &[&["bucket", "prefix", "delimiter", "upload-id", "marker"], LIST]),
        leaf("list-parts", "파트 목록 조회", M::ListParts, &[BK, &["upload-id!", "part-number"], LIST]),
        leaf("upload", "create + upload-part + complete를 한 번에", M::ManualUpload, &[BK, &["file!", "part-size"]]),
    ]),
    group("backend", "S3backend 서비스 제어", &[
        leaf("pause", "서비스 일시정지", M::S3backendPause, &[&["service-type!", "address!", "port"], PRINT]),
        leaf("resume", "서비스 재개", M::S3backendResume, &[&["service-type!", "address!", "port"], PRINT]),
    ]),
    group("test", "성능·기능 테스트 (설정 파일 값을 옵션으로 덮어쓴다)", &[
        leaf("prepare", "정해진 수만큼 업로드(이미 있으면 건너뜀)", M::Prepare, &[LOAD]),
        leaf("prepare-dir", "정해진 수만큼 폴더(디렉터리 마커) 생성", M::PrepareDir, &[LOAD]),
        leaf("put", "PutObject 테스트", M::PutTest, &[LOAD]),
        leaf("new-put", "prepare와 같고 요청마다 새 클라이언트 생성", M::NewPutTest, &[LOAD]),
        leaf("head", "HeadObject 테스트", M::HeadTest, &[LOAD]),
        leaf("get", "GetObject 랜덤 테스트 (먼저 prepare 필요)", M::GetTest, &[LOAD]),
        leaf("get-v2", "GetObject 순차 테스트 (먼저 prepare 필요)", M::GetTestV2, &[LOAD]),
        leaf("get-v3", "ListObjects 뒤 GetObject 테스트", M::GetTestV3, &[LOAD]),
        leaf("get-all", "GetObject 전체 순차 테스트", M::GetTestAll, &[LOAD]),
        leaf("new-get", "get-v2와 같고 요청마다 새 클라이언트 생성", M::NewGetTest, &[LOAD]),
        leaf("delete", "DeleteObject 테스트", M::DeleteTest, &[LOAD]),
        leaf("delete-v2", "prepare한 객체를 순차로 모두 삭제", M::DeleteTestV2, &[LOAD]),
        leaf("new-del", "delete-v2와 같고 요청마다 새 클라이언트 생성", M::NewDelTest, &[LOAD]),
        leaf("delete-version", "버전 객체 삭제 테스트", M::DeleteTestVersion, &[LOAD]),
        leaf("delete-directory", "ListObjects로 디렉터리 삭제 테스트", M::DeleteDirectoryTest, &[LOAD]),
        leaf("mix", "Put·Get을 비율대로 정해진 시간 동안", M::MixTest, &[LOAD]),
        leaf("mix-v2", "읽기·쓰기 스레드를 따로 두고 테스트 (먼저 prepare 필요)", M::MixV2Test, &[LOAD]),
        leaf("new-mix", "all과 같고 요청마다 새 클라이언트 생성", M::NewMixTest, &[LOAD]),
        leaf("put-get", "Put, Get 순차 테스트", M::PutGetTest, &[LOAD]),
        leaf("all", "Put, Get, Delete 순차 테스트", M::AllTest, &[LOAD]),
        leaf("full", "모든 테스트를 순서대로", M::FullTest, &[LOAD]),
        leaf("upload", "AWS 상위 API 업로드 테스트", M::UploadTest, &[LOAD]),
        leaf("download", "AWS 상위 API 다운로드 테스트", M::DownloadTest, &[LOAD]),
        leaf("multipart-upload", "멀티파트 업로드 테스트", M::MultipartUploadTest, &[LOAD]),
        leaf("multipart-upload-v2", "멀티파트 업로드·다운로드 테스트", M::MultipartUploadAndDownloadTest, &[LOAD]),
        leaf("multi-upload", "같은 객체 동시 업로드 테스트", M::MultiUploadTest, &[LOAD, &["key"]]),
        leaf("multi-delete", "단일 버킷 DeleteObject 테스트", M::MultiDeleteTest, &[LOAD, &["key"]]),
        leaf("duplicate", "중복 업로드 테스트", M::DuplicateTest, &[LOAD]),
        leaf("range-read", "객체 하나를 Range로 순차 읽기", M::RangeReadTest, &[LOAD, &["key!", "range-list"]]),
        leaf("range-copy", "원본을 Range로 읽어 멀티파트로 업로드", M::RangeReadCopy, &[LOAD, &["key!", "source", "source-key!"]]),
        leaf("directory-download", "폴더 다운로드 테스트", M::DirectoryDownloadTest, &[LOAD, &["file!"]]),
        leaf("file-list", "파일 목록(--path)을 읽어 다운로드 테스트", M::FileListDownloadTest, &[LOAD, &["file!"]]),
        leaf("io", "폴더를 올렸다 내려받아 md5로 비교", M::IoTest, &[LOAD, &["source", "target"]]),
        leaf("put-tag", "태그를 붙여 업로드", M::PutTagTest, &[LOAD]),
        leaf("find-tag", "put-tag로 올린 태그 조회", M::FindTagTest, &[LOAD, &["tag!"]]),
        leaf_with("compare", "원본·대상 버킷의 객체가 같은지 비교", M::CompareTest, &[LOAD, &["main-only"]], |o| o.another = true),
        leaf("list-object", "ListObjects 테스트", M::ListObjTest, &[LOAD]),
        leaf("used-size", "버킷 UsedSize 확인", M::UsedSizeTest, &[LOAD]),
        leaf("lifecycle", "수명 주기 만료 기한 확인", M::LifecycleTest, &[LOAD]),
        leaf("access-ips", "IP 접근 제어 테스트", M::AccessIpsTest, &[LOAD]),
        leaf("replication", "복제 테스트", M::ReplicationTest, &[LOAD]),
        leaf("mover", "ifsMover용 테스트", M::MoverTest, &[LOAD]),
        leaf("aws", "AWS 다중 테스트", M::AWSTest, &[LOAD]),
        leaf("multi-system-list", "다중 시스템 목록 테스트", M::MultiSystemListTest, &[LOAD, &["flag"]]),
        leaf("multi-system-upload", "다중 시스템 업로드 테스트", M::MultiSystemUploadTest, &[LOAD]),
        leaf("multi-system-up-down", "다중 시스템 업로드·다운로드 테스트", M::MultiSystemUpDownTest, &[LOAD]),
        leaf("multi-system-all", "다중 시스템 업로드·다운로드·삭제 테스트", M::MultiSystemAllTest, &[LOAD]),
    ]),
    group("local", "로컬 파일시스템 테스트", &[
        leaf("prepare", "Prepare", M::LocalPrepareTest, &[LOCAL]),
        leaf("put", "Put", M::LocalPutTest, &[LOCAL]),
        leaf("get", "랜덤 Get", M::LocalGetTest, &[LOCAL]),
        leaf("get-v2", "순차 Get", M::LocalGetTestV2, &[LOCAL]),
        leaf("put-get", "Put, Get", M::LocalPutGetTest, &[LOCAL]),
        leaf("delete", "Delete", M::LocalDeleteTest, &[LOCAL]),
        leaf("multipart-prepare", "멀티파트 Prepare", M::LocalMultipartPrepareTest, &[LOCAL]),
        leaf("multipart-put", "멀티파트 Put", M::LocalMultipartPutTest, &[LOCAL]),
        leaf("multipart-get", "멀티파트 랜덤 Get", M::LocalMultipartGetTest, &[LOCAL]),
        leaf("multipart-get-v2", "멀티파트 순차 Get", M::LocalMultipartGetTestV2, &[LOCAL]),
        leaf("multipart-put-get", "멀티파트 Put, Get", M::LocalMultipartPutGetTest, &[LOCAL]),
    ]),
];

/// Controller가 Worker에 보낼 수 있는 테스트.
const CONTROLLER_TESTS: &[(&str, &str, MenuList)] = &[
    ("prepare", "Prepare", M::Prepare),
    ("put", "Put", M::PutTest),
    ("get", "Get", M::GetTest),
    ("delete", "Delete", M::DeleteTest),
    ("mix", "Mix", M::MixTest),
];
const CONTROLLER_ARGS: &[&str] = &["save", "check", "start", "not-empty", "bulk", "count"];

/// 트리의 모든 명령을 `(경로, 명령)`으로 돌려준다(경로는 `["bucket", "cors", "get"]` 형식).
pub fn leaves() -> Vec<(Vec<&'static str>, &'static Leaf)> {
    fn walk(
        nodes: &'static [Node],
        path: &mut Vec<&'static str>,
        out: &mut Vec<(Vec<&'static str>, &'static Leaf)>,
    ) {
        for node in nodes {
            match node {
                Node::Group { name, children, .. } => {
                    path.push(name);
                    walk(children, path, out);
                    path.pop();
                }
                Node::Leaf(leaf) => {
                    path.push(leaf.name);
                    out.push((path.clone(), leaf));
                    path.pop();
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(TREE, &mut Vec::new(), &mut out);
    out
}

// ---------------------------------------------------------------------------------------------
// clap 명령 만들기
// ---------------------------------------------------------------------------------------------

const TEMPLATE: &str = "{about-with-newline}\n사용법: {usage}\n\n{all-args}{after-help}";

fn parse_size(value: &str) -> Result<i64, String> {
    ps3_config::util::size_to_long(value)
        .map_err(|_| format!("크기 형식이 아닙니다: {value} (예: 4K, 10M, 1G)"))
}

fn parse_size_list(value: &str) -> Result<Vec<i64>, String> {
    value.split(',').map(parse_size).collect()
}

fn build_arg(def: &'static ArgDef, required: bool) -> Arg {
    let mut arg = Arg::new(def.name)
        .long(def.name)
        .help(def.help)
        .required(required)
        .help_heading("옵션");
    if let Some(short) = def.short {
        arg = arg.short(short);
    }
    match def.kind {
        Kind::Flag(_) => arg.action(ArgAction::SetTrue),
        Kind::Text(_) => arg.value_name(def.value_name).value_hint(def.hint),
        Kind::Int(_) => arg
            .value_name(def.value_name)
            .value_parser(clap::value_parser!(i32))
            .allow_negative_numbers(true),
        Kind::Size(_) => arg
            .value_name(def.value_name)
            .value_parser(parse_size)
            .allow_negative_numbers(true),
        Kind::Bool(_) => arg
            .value_name(def.value_name)
            .value_parser(clap::value_parser!(bool)),
        Kind::Choice(values, _) => arg
            .value_name(def.value_name)
            .value_parser(PossibleValuesParser::new(values))
            .ignore_case(true),
        Kind::SizeList(_) => arg
            .value_name(def.value_name)
            .value_parser(parse_size_list)
            .action(ArgAction::Append),
    }
}

fn base_command(name: &'static str, about: &'static str) -> Command {
    Command::new(name)
        .about(about)
        .help_template(TEMPLATE)
        .subcommand_help_heading("명령")
        .subcommand_value_name("명령")
        .disable_help_subcommand(true)
        .args_override_self(true)
}

fn leaf_command(leaf: &'static Leaf) -> Command {
    let mut command = base_command(leaf.name, leaf.about);
    for name in leaf.args.iter().flat_map(|names| names.iter()) {
        let (name, required) = match name.strip_suffix('!') {
            Some(name) => (name, true),
            None => (*name, false),
        };
        command = command.arg(build_arg(find_arg(name), required));
    }
    if let Some(notes) = dispatch::help_notes(leaf.menu) {
        command = command.after_help(notes);
    }
    command
}

fn node_command(node: &'static Node) -> Command {
    match node {
        Node::Leaf(leaf) => leaf_command(leaf),
        Node::Group {
            name,
            about,
            children,
        } => base_command(name, about)
            .subcommand_required(true)
            .arg_required_else_help(true)
            .subcommands(children.iter().map(node_command)),
    }
}

fn controller_command() -> Command {
    let mut command = base_command(
        "controller",
        "분산 테스트 Controller: Worker에 테스트를 보내고 CSV/JSON 결과를 모은다",
    )
    .after_help("테스트를 고르지 않으면 설정 파일에 정한 테스트를 돌린다.");
    for name in CONTROLLER_ARGS {
        command = command.arg(build_arg(find_arg(name), false).global(true));
    }
    command.subcommands(
        CONTROLLER_TESTS
            .iter()
            .map(|(name, about, _)| base_command(name, about)),
    )
}

fn user_name_arg() -> Arg {
    Arg::new("name")
        .required(true)
        .value_name("NAME")
        .help_heading("인자")
        .help("사용자 섹션 이름(공백이 있으면 따옴표로 감싼다. 예: \"Main User\")")
}

fn user_command() -> Command {
    base_command("user", "config.ini의 사용자(URL·Access Key·Secret Key) 관리")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(base_command("list", "사용자 목록 출력(Secret Key는 출력하지 않는다)"))
        .subcommand(
            base_command("add", "사용자 추가·수정: 항목마다 묻고, 이미 있는 값은 [ ]에 보여 준다(Enter면 그대로)")
                .after_help(
                    "공통 옵션 --url, --access-key, --secret-key와 --region으로 준 항목은 묻지 않는다. 터미널이 아니면 묻지 않고 기존 값을 쓴다.",
                )
                .arg(user_name_arg())
                .arg(
                    Arg::new("region")
                        .long("region")
                        .value_name("REGION")
                        .help_heading("옵션")
                        .help("RegionName 값"),
                ),
        )
        .subcommand(
            base_command("remove", "사용자 삭제(Main User, Alt User는 지울 수 없다)")
                .arg(user_name_arg())
                .arg(
                    Arg::new("yes")
                        .short('y')
                        .long("yes")
                        .action(ArgAction::SetTrue)
                        .help_heading("옵션")
                        .help("확인 없이 지운다"),
                ),
        )
        .subcommand(
            base_command("check", "ListBuckets로 접속과 키를 확인한다").arg(user_name_arg()),
        )
}

fn parse_user(matches: &ArgMatches) -> Invocation {
    let (action, sub) = matches.subcommand().expect("clap이 확인한 하위 명령");
    let mut o = CommandOptions::default();
    apply_names(GLOBAL.iter().copied(), sub, &mut o);
    let name = || sub.get_one::<String>("name").expect("필수 인자").clone();
    let action = match action {
        "list" => UserAction::List,
        "add" => UserAction::Add {
            name: name(),
            url: o.url.take(),
            access_key: o.access_key.take(),
            secret_key: o.secret_key.take(),
            region: sub.get_one::<String>("region").cloned(),
        },
        "remove" => UserAction::Remove {
            name: name(),
            yes: sub.get_flag("yes"),
        },
        "check" => UserAction::Check { name: name() },
        _ => unreachable!("등록한 하위 명령"),
    };
    Invocation::User(action, o.config_path)
}

/// `ps3` 명령 전체.
pub fn build() -> Command {
    let mut root = base_command("ps3", "S3 호환 스토리지 기능·성능 검증 도구")
        .arg_required_else_help(true)
        .disable_help_flag(true)
        .disable_version_flag(true)
        .arg(
            Arg::new("help")
                .short('h')
                .long("help")
                .action(ArgAction::Help)
                .help("도움말 출력")
                .global(true)
                .help_heading("공통 옵션"),
        )
        .arg(
            Arg::new("version")
                .short('v')
                .long("version")
                .action(ArgAction::SetTrue)
                .help("버전 출력")
                .help_heading("공통 옵션"),
        );
    for name in GLOBAL {
        root = root.arg(
            build_arg(find_arg(name), false)
                .global(true)
                .help_heading("공통 옵션"),
        );
    }
    root.subcommands(TREE.iter().map(node_command))
        .subcommand(controller_command())
        .subcommand(user_command())
        .subcommand(base_command("worker", "분산 테스트 Worker HTTP 서버 실행"))
        .subcommand(
            base_command("completion", "셸 자동완성 스크립트 출력")
                .after_help("예: ps3 completion bash > /etc/bash_completion.d/ps3")
                .arg(
                    Arg::new("shell")
                        .required(true)
                        .value_name("SHELL")
                        .value_parser(clap::value_parser!(Shell))
                        .help("bash, zsh, fish, powershell, elvish"),
                ),
        )
        .subcommand(base_command("version", "버전 출력"))
}

// ---------------------------------------------------------------------------------------------
// 파싱
// ---------------------------------------------------------------------------------------------

fn apply(def: &ArgDef, matches: &ArgMatches, o: &mut O) {
    let id = def.name;
    match def.kind {
        Kind::Flag(set) => {
            if matches.get_flag(id) {
                set(o);
            }
        }
        Kind::Text(set) | Kind::Choice(_, set) => {
            if let Some(value) = matches.get_one::<String>(id) {
                set(o, value.clone());
            }
        }
        Kind::Int(set) => {
            if let Some(value) = matches.get_one::<i32>(id) {
                set(o, *value);
            }
        }
        Kind::Size(set) => {
            if let Some(value) = matches.get_one::<i64>(id) {
                set(o, *value);
            }
        }
        Kind::Bool(set) => {
            if let Some(value) = matches.get_one::<bool>(id) {
                set(o, *value);
            }
        }
        Kind::SizeList(set) => {
            for value in matches
                .get_many::<Vec<i64>>(id)
                .into_iter()
                .flatten()
                .flatten()
            {
                set(o, *value);
            }
        }
    }
}

fn apply_names<'a>(names: impl IntoIterator<Item = &'a str>, matches: &ArgMatches, o: &mut O) {
    for name in names {
        apply(find_arg(name.trim_end_matches('!')), matches, o);
    }
}

/// 트리에서 하위 명령을 따라 내려가 실행할 명령과 그 매치를 찾는다.
fn find_leaf<'m>(
    nodes: &'static [Node],
    matches: &'m ArgMatches,
) -> Option<(&'static Leaf, &'m ArgMatches)> {
    let (name, sub) = matches.subcommand()?;
    let node = nodes.iter().find(|node| match node {
        Node::Group { name: n, .. } => *n == name,
        Node::Leaf(leaf) => leaf.name == name,
    })?;
    match node {
        Node::Group { children, .. } => find_leaf(children, sub),
        Node::Leaf(leaf) => Some((leaf, sub)),
    }
}

/// 명령행 인자(프로그램 이름 제외)를 파싱한다. 도움말 요청과 잘못된 인자는 clap 오류로 돌려준다.
pub fn parse<I, T>(args: I) -> Result<Invocation, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    let matches = build().try_get_matches_from(
        std::iter::once("ps3".into()).chain(args.into_iter().map(Into::into)),
    )?;
    if matches.get_flag("version") {
        return Ok(Invocation::Version);
    }
    let Some((name, sub)) = matches.subcommand() else {
        return Ok(Invocation::Help);
    };
    let mut o = CommandOptions::default();
    match name {
        "version" => return Ok(Invocation::Version),
        "user" => return Ok(parse_user(sub)),
        "completion" => {
            let shell = *sub.get_one::<Shell>("shell").expect("필수 인자");
            return Ok(Invocation::Completion(shell));
        }
        "worker" => {
            apply_names(GLOBAL.iter().copied(), sub, &mut o);
            return Ok(Invocation::Worker(o));
        }
        "controller" => {
            let (test_matches, menu) = match sub.subcommand() {
                Some((test, test_matches)) => {
                    let menu = CONTROLLER_TESTS
                        .iter()
                        .find(|(n, _, _)| *n == test)
                        .map(|(_, _, menu)| *menu)
                        .expect("등록한 테스트");
                    (test_matches, menu)
                }
                None => (sub, MenuList::None),
            };
            o.menu = menu;
            apply_names(
                GLOBAL.iter().chain(CONTROLLER_ARGS).copied(),
                test_matches,
                &mut o,
            );
            return Ok(Invocation::Controller(o));
        }
        _ => {}
    }
    let (leaf, leaf_matches) = find_leaf(TREE, &matches).expect("clap이 확인한 하위 명령");
    o.menu = leaf.menu;
    if let Some(preset) = leaf.preset {
        preset(&mut o);
    }
    apply_names(GLOBAL.iter().copied(), leaf_matches, &mut o);
    apply_names(
        leaf.args.iter().flat_map(|names| names.iter().copied()),
        leaf_matches,
        &mut o,
    );
    Ok(Invocation::Run(o))
}

/// 셸 자동완성 스크립트를 `out`에 쓴다.
pub fn write_completion(shell: Shell, out: &mut dyn std::io::Write) {
    clap_complete::generate(shell, &mut build(), "ps3", out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_tree_is_valid() {
        build().debug_assert();
    }

    #[test]
    fn every_arg_name_exists() {
        for (path, leaf) in leaves() {
            for name in leaf.args.iter().flat_map(|names| names.iter()) {
                assert!(
                    ARGS.iter()
                        .any(|def| def.name == name.trim_end_matches('!')),
                    "{}: {name}",
                    path.join(" ")
                );
            }
        }
    }

    #[test]
    fn every_menu_is_reachable_once() {
        let mut seen = std::collections::HashMap::new();
        for (path, leaf) in leaves() {
            // Encryption은 켜기·끄기 두 명령이 같은 메뉴를 쓴다.
            if leaf.menu == MenuList::Encryption {
                continue;
            }
            if let Some(previous) = seen.insert(leaf.menu, path.join(" ")) {
                panic!("{:?}: {previous}, {}", leaf.menu, path.join(" "));
            }
        }
    }

    fn run(args: &[&str]) -> CommandOptions {
        match parse(args).unwrap_or_else(|e| panic!("{args:?}: {e}")) {
            Invocation::Run(o) => o,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parses_leaf_options() {
        let o = run(&[
            "object",
            "get",
            "-b",
            "bk",
            "-k",
            "a/b",
            "--start-byte",
            "1K",
            "--debug",
            "-c",
            "x.ini",
        ]);
        assert_eq!(o.menu, MenuList::GetObject);
        assert_eq!(o.bucket_name.as_deref(), Some("bk"));
        assert_eq!(o.key.as_deref(), Some("a/b"));
        assert_eq!(o.start_byte, 1000);
        assert!(o.debug);
        assert_eq!(o.config_path.as_deref(), Some("x.ini"));
    }

    #[test]
    fn parses_presets_and_lists() {
        let o = run(&["bucket", "encryption", "disable-sse-s3"]);
        assert_eq!((o.menu, o.flag), (MenuList::Encryption, false));
        let o = run(&["test", "compare", "--main-only"]);
        assert_eq!((o.menu, o.another), (MenuList::CompareTest, false));
        let o = run(&[
            "test",
            "range-read",
            "-k",
            "x",
            "--range-list",
            "1K,2K",
            "--range-list",
            "4",
        ]);
        assert_eq!(o.range_list, vec![1000, 2000, 4]);
        let o = run(&["object", "put", "-k", "x", "--checksum-type", "crc32c"]);
        assert_eq!(
            o.checksum_type,
            ps3_s3::ChecksumAlgorithm::from_name("CRC32C")
        );
    }

    #[test]
    fn rejects_missing_required_and_bad_values() {
        assert!(parse(["object", "get"]).is_err());
        assert!(parse(["object", "get", "-k", "x", "--size", "abc"]).is_err());
        assert!(parse(["bucket", "list", "--key", "x"]).is_err());
    }

    #[test]
    fn parses_distributed_modes() {
        match parse(["controller", "-s", "out", "mix"]).unwrap() {
            Invocation::Controller(o) => {
                assert_eq!(o.menu, MenuList::MixTest);
                assert_eq!(o.save.as_deref(), Some("out"));
            }
            other => panic!("{other:?}"),
        }
        match parse(["controller", "-c", "c.ini"]).unwrap() {
            Invocation::Controller(o) => assert_eq!(
                (o.menu, o.config_path.as_deref()),
                (MenuList::None, Some("c.ini"))
            ),
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            parse(["worker", "-c", "w.ini"]).unwrap(),
            Invocation::Worker(_)
        ));
    }
}
