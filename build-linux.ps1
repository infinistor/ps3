# ps3 Linux 빌드·배포 스크립트
#
# rust:alpine 컨테이너(Docker Desktop 필요)에서 x86_64-unknown-linux-musl 정적 바이너리로 빌드하고 RPM으로 묶는다. 필요한
# 라이브러리가 모두 들어 있어 대상 장비의 glibc 버전과 관계없이 x86_64 Linux에서 그대로 실행된다. 대상은 RedHat 계열
# (CentOS 7.9, Rocky 8.10, Rocky 10.1에서 확인)이고, CentOS 7의 rpm 4.11도 읽을 수 있게 RPM은 gzip으로 압축한다.
#
#   [1/2] 이전 출력 정리   dist/linux
#   [2/2] 빌드·RPM         버전은 `태그_커밋수_해시`. 컨테이너 안에서 packaging/linux-build.sh를 실행한다.
#                          dist/linux/ps3-<태그>-<커밋수>.g<해시>.x86_64.rpm: /usr/bin/ps3, bash·zsh·fish 자동완성,
#                          /etc/ps3/config.ini(sample.ini, 업그레이드 때 보존), 샘플 ini는 /usr/share/doc/ps3, 로그는 /var/log/ps3
#   [배포]                 -Targets의 각 `user@host`에 RPM을 올려 `rpm -Uvh`로 설치하고 `ps3 --version`으로 확인한다.
#                          같은 버전이나 낮은 버전도 덮어 설치한다. 이미 고친 /etc/ps3/config.ini는 그대로 둔다.
#
# 사용법(저장소 루트에서):
#   pwsh ./build-linux.ps1                                  # 빌드 후 기본 대상에 설치
#   pwsh ./build-linux.ps1 -SkipDeploy                      # 빌드만
#   pwsh ./build-linux.ps1 -Targets root@192.168.31.103, root@192.168.31.104
param(
	[string]$OutputDir = (Join-Path $PSScriptRoot "dist\linux"),
	[string[]]$Targets = @(
		"root@192.168.11.156"
	),
	[switch]$SkipDeploy
)

$ErrorActionPreference = "Stop"

$ProjectName = "ps3"
$ProjectRoot = $PSScriptRoot

Write-Host "=====================================" -ForegroundColor Cyan
Write-Host "ps3 Linux 빌드 스크립트" -ForegroundColor Cyan
Write-Host "=====================================" -ForegroundColor Cyan
Write-Host ""

function Get-GitValue([string[]]$GitArgs, [string]$Default) {
	try {
		$value = (git -C $ProjectRoot @GitArgs 2>$null) -replace "`n", "" -replace "`r", ""
		if ([string]::IsNullOrEmpty($value)) { $Default } else { $value }
	}
	catch { $Default }
}
$GitTag = Get-GitValue @("describe", "--tags", "--abbrev=0") "v0.0.0"
$GitCommitCount = Get-GitValue @("rev-list", "--count", "HEAD") "0"
$GitShortHash = Get-GitValue @("rev-parse", "--short", "HEAD") "unknown"
$Version = "${GitTag}_${GitCommitCount}_${GitShortHash}"
# RPM 버전은 태그에서 v를 뗀 값, 릴리스는 `커밋수.g해시`
$RpmVersion = $GitTag.TrimStart("v")
$RpmRelease = "${GitCommitCount}.g${GitShortHash}"

# Step 1: Clean
Write-Host "[1/2] 이전 출력 정리 중..." -ForegroundColor Yellow
if (Test-Path $OutputDir) {
	Remove-Item -Path $OutputDir -Recurse -Force
	Write-Host "  - 삭제됨: $OutputDir" -ForegroundColor Gray
}
New-Item -ItemType Directory -Force $OutputDir | Out-Null
Write-Host "  정리 완료!" -ForegroundColor Green
Write-Host ""

# Step 2: Build (레지스트리 캐시는 이름 있는 볼륨, 빌드 결과는 Windows 빌드와 섞이지 않게 target/linux)
Write-Host "[2/2] Linux 정적 바이너리·RPM 빌드 중 (x86_64-unknown-linux-musl, 버전 $Version)..." -ForegroundColor Yellow
docker run --rm -v "${ProjectRoot}:/src" -v ps3-cargo-registry:/usr/local/cargo/registry -w /src rust:alpine `
	sh packaging/linux-build.sh $RpmVersion $RpmRelease
if ($LASTEXITCODE -ne 0) {
	Write-Host "  빌드 실패!" -ForegroundColor Red
	exit $LASTEXITCODE
}
$Rpm = Get-ChildItem -Path (Join-Path $ProjectRoot "target\linux\rpm") -Filter "*.rpm" | Select-Object -First 1
if (-not $Rpm) {
	Write-Host "  RPM 파일을 찾을 수 없습니다!" -ForegroundColor Red
	exit 1
}
Copy-Item -Path $Rpm.FullName -Destination $OutputDir -Force
$RpmPath = Join-Path $OutputDir $Rpm.Name
Write-Host "  빌드 완료! (RPM: $($Rpm.Name))" -ForegroundColor Green
Write-Host ""

# Deploy
$Deployed = @()
if (-not $SkipDeploy) {
	Write-Host "[배포] 대상 $($Targets.Count)곳에 RPM 설치 중..." -ForegroundColor Yellow
	$RemoteRpm = "/tmp/$($Rpm.Name)"
	foreach ($target in $Targets) {
		if ($target.Contains(":")) {
			Write-Host "  - 오류: '$target'은 user@host 형식이어야 합니다(경로는 받지 않습니다)." -ForegroundColor Red
			exit 1
		}
		scp -q -o BatchMode=yes -o ConnectTimeout=10 $RpmPath "${target}:$RemoteRpm"
		if ($LASTEXITCODE -ne 0) {
			Write-Host "  - 실패: $target (업로드)" -ForegroundColor Red
			exit $LASTEXITCODE
		}
		$output = ssh -n -o BatchMode=yes $target `
			"rpm -Uvh --replacepkgs --oldpackage '$RemoteRpm'; rc=`$?; rm -f '$RemoteRpm'; [ `$rc -eq 0 ] && ps3 --version"
		if ($LASTEXITCODE -ne 0) {
			Write-Host ($output | Out-String) -ForegroundColor Gray
			Write-Host "  - 실패: $target (설치)" -ForegroundColor Red
			exit $LASTEXITCODE
		}
		$remoteVersion = ($output | Select-Object -Last 1 | Out-String).Trim()
		Write-Host "  - 설치 $target done ($remoteVersion)" -ForegroundColor Gray
		$Deployed += $target
	}
	Write-Host "  배포 완료!" -ForegroundColor Green
	Write-Host ""
}

# Summary
Write-Host "=====================================" -ForegroundColor Cyan
Write-Host "빌드가 성공적으로 완료되었습니다!" -ForegroundColor Green
Write-Host "=====================================" -ForegroundColor Cyan
Write-Host "RPM: $RpmPath (설치: rpm -Uvh $($Rpm.Name))" -ForegroundColor White
foreach ($target in $Deployed) { Write-Host "배포: $target" -ForegroundColor White }
Write-Host ""
