$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with $LASTEXITCODE" }
}
function Test-Launcher([string]$Path, [string]$Option) {
    $process = Start-Process -FilePath $Path -ArgumentList $Option -PassThru
    if (-not $process.WaitForExit(100000)) {
        Stop-Process -Id $process.Id -Force
        throw "$Option timed out"
    }
    if ($process.ExitCode -ne 0) { throw "$Option failed with $($process.ExitCode)" }
}

Invoke-Checked cargo @('test','--release','--locked')
$sdk = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin'
$rc = Get-ChildItem "$sdk/*/x64/rc.exe" | Sort-Object FullName -Descending | Select-Object -First 1
if (!$rc) { throw 'Windows SDK resource compiler is required' }
New-Item -ItemType Directory -Force .build | Out-Null
$res = Join-Path $PWD '.build/launcher.res'
Invoke-Checked $rc.FullName @('/nologo',"/fo$res",'packaging/windows/launcher.rc')
Invoke-Checked cargo @('rustc','--locked','--release','--','-C',"link-arg=$res")
New-Item -ItemType Directory -Force .build/dist-win/AthiliaLauncher | Out-Null
Copy-Item target/release/athilia-launcher.exe .build/dist-win/AthiliaLauncher/AthiliaLauncher.exe -Force
$exe = (Resolve-Path '.build/dist-win/AthiliaLauncher/AthiliaLauncher.exe').Path
$env:ATHILIA_DATA_DIR = Join-Path $env:TEMP ("Athilia-test-" + [guid]::NewGuid())
Test-Launcher $exe '--smoke-test'
Test-Launcher $exe '--ui-test'
New-Item -ItemType Directory -Force .build/installers | Out-Null
$nsis = Join-Path ${env:ProgramFiles(x86)} 'NSIS/makensis.exe'
if (!(Test-Path $nsis)) { $nsis = (Get-Command makensis.exe).Source }
$installer = (Resolve-Path 'packaging/windows-installer.nsi').Path
Invoke-Checked $nsis @('/V3',"/DPACKAGING=$PSScriptRoot",$installer)
