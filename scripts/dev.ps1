param(
    # The file to open; without it the viewer opens the files that were open before its restart
    # (target/dev/session.txt), or the test model the first time.
    [string]$Model = '',
    [switch]$Stop,
    [switch]$Once,
    # Parallel compile jobs; 0 leaves it to cargo.
    [int]$Jobs = 0,
    # The product to start with (viewer, modeller, platform, ...); without it the last one used.
    [string]$Product = '',
    # Seconds without a change before a build starts.
    [int]$Quiet = 1,
    # Let the remote control of the viewer answer (off by default, for a viewer that runs beside).
    [switch]$Remote,
    # The page of the BIM platform too: keeps its server running, and after the desktop build
    # builds the viewer for the web whenever the source is newer than it.
    [switch]$Web,
    # The folder the builds go to, when another program builds into target/ of this checkout too
    # (two builds of different sources in one folder take each other's parts): a folder of its own.
    [string]$BuildFolder = ''
)

# A local native dev viewer. Source changes rebuild incrementally (the normal target/ cache, shared
# with `cargo build` and `cargo test` in this checkout) and restart only the viewer started here,
# which then opens the same files in the same tabs: it is closed as with its close button (it asks
# about work not saved) and never while somebody works in it. The viewer runs from a copy of the build, so the
# next build can link while it is open. A failed build leaves the last working viewer open.
$projectRoot = Split-Path -Parent $PSScriptRoot
$buildRoot = $(if ($BuildFolder) { $BuildFolder } else { Join-Path $projectRoot 'target' })
if ($BuildFolder) { $env:CARGO_TARGET_DIR = $buildRoot }
$outputRoot = Join-Path $projectRoot 'target/dev'
New-Item -ItemType Directory -Path $outputRoot -Force | Out-Null
$stopFile = Join-Path $outputRoot 'stop'
if ($Stop) { Set-Content -LiteralPath $stopFile -Value 'stop'; return }
# one watcher per checkout; a second one leaves the first (and its stop request) alone
try {
    $watchLock = [IO.File]::Open((Join-Path $outputRoot 'watch.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
} catch {
    Write-Host 'Another dev watcher runs in this checkout; stop it with scripts/dev.ps1 -Stop (it stops after its build).'
    exit 1
}
if (Test-Path -LiteralPath $stopFile) { Remove-Item -LiteralPath $stopFile }
$viewerProcess = $null
$statusFile = Join-Path $outputRoot 'status.json'
$buildLog = Join-Path $outputRoot 'build.log'
$sessionFile = Join-Path $outputRoot 'session.txt'
$runFolder = Join-Path $outputRoot 'run'

function Write-DevStatus([string]$Phase, [string]$Detail) {
    @{ phase = $Phase; detail = $Detail; time = [DateTime]::UtcNow.ToString('o'); watcherPid = $PID;
       viewerPid = $(if ($viewerProcess) { $viewerProcess.Id } else { $null }) } |
        ConvertTo-Json | Set-Content -LiteralPath $statusFile -Encoding utf8
    Write-Host "[$(Get-Date -Format HH:mm:ss)] $Detail"
}

function Get-SourceFiles {
    $files = Get-ChildItem -LiteralPath (Join-Path $projectRoot 'src'), (Join-Path $projectRoot 'assets'),
        (Join-Path $projectRoot 'locales'), (Join-Path $projectRoot 'crates'),
        (Join-Path $projectRoot 'vendor/openaec-ui/src') -Recurse -File |
        Where-Object { $_.FullName -notmatch '\\(target|tests|examples)\\' }
    $files += Get-Item -LiteralPath (Join-Path $projectRoot 'Cargo.toml'), (Join-Path $projectRoot 'Cargo.lock'),
        (Join-Path $projectRoot 'build.rs'), (Join-Path $projectRoot '.cargo/config.toml')
    $files
}

function Get-SourceStamp {
    (Get-SourceFiles | Sort-Object FullName | ForEach-Object { "$($_.FullName)|$($_.Length)|$($_.LastWriteTimeUtc.Ticks)" }) -join "`n"
}

Add-Type -Namespace Dev -Name Input -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct Last { public uint Size; public uint Tick; }
[DllImport("user32.dll")] static extern bool GetLastInputInfo(ref Last last);
[DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] static extern bool IsIconic(IntPtr window);
public static bool Minimised(IntPtr window) { return IsIconic(window); }
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
public static double IdleSeconds() {
    Last last = new Last(); last.Size = 8; GetLastInputInfo(ref last);
    return unchecked((uint)Environment.TickCount - last.Tick) / 1000.0;
}
public static uint FrontProcess() { uint process; GetWindowThreadProcessId(GetForegroundWindow(), out process); return process; }
'@

# Closes the viewer as its own close button does, so it asks about work not saved, and waits until
# it is closed. While somebody works in it, nothing is closed. A viewer that does not close when
# asked (a minimised window may not answer) and holds no work not saved (it keeps a copy of such
# work beside its preferences, named after its process) is ended. False: the watcher has to stop.
function Close-Viewer {
    $asked = $false
    $script:wasMinimised = $false
    $since = $null
    $copies = Join-Path $env:APPDATA 'OpenAEC/Open BIM Suite/recovery'
    while ($script:viewerProcess -and !$script:viewerProcess.HasExited) {
        if (Test-Path -LiteralPath $stopFile) { return $false }
        if (!$asked) {
            $works = [Dev.Input]::FrontProcess() -eq $script:viewerProcess.Id -and [Dev.Input]::IdleSeconds() -lt 20
            if (!$works) {
                Write-DevStatus 'ready' 'A new build is ready; closing the viewer (it asks about work not saved).'
                $script:viewerProcess.Refresh()
                $script:wasMinimised = [Dev.Input]::Minimised($script:viewerProcess.MainWindowHandle)
                $asked = $script:viewerProcess.CloseMainWindow()
                $since = Get-Date
            }
        } elseif (((Get-Date) - $since).TotalSeconds -gt 20) {
            $unsaved = (Test-Path -LiteralPath $copies) -and (Get-ChildItem -LiteralPath $copies -Filter "$($script:viewerProcess.Id)-*" -ErrorAction SilentlyContinue)
            if (!$unsaved) { Stop-Process -Id $script:viewerProcess.Id -ErrorAction SilentlyContinue }
        }
        Start-Sleep -Seconds 1
    }
    $true
}

# Ends a build that the source has overtaken, with the compilers it started.
function Stop-Build($Build) {
    if ($Build -and !$Build.HasExited) { & taskkill /PID $Build.Id /T /F *> $null }
}

function Start-Page {
    $page = Join-Path $projectRoot 'web/platform'
    if (!(Test-Path -LiteralPath (Join-Path $page 'node_modules'))) { return }
    if (Get-NetTCPConnection -LocalPort 5180 -State Listen -ErrorAction SilentlyContinue) { return }
    $server = Start-Process -FilePath 'node' -ArgumentList 'node_modules/vite/bin/vite.js' -WorkingDirectory $page -WindowStyle Hidden -PassThru
    try { $server.PriorityClass = 'Normal' } catch {}
    Start-Sleep -Seconds 2
}

# The viewer for the web, when the source is newer than it. A change to the source ends the build.
function Build-Web {
    $folder = Join-Path $projectRoot 'web/platform/public/viewer'
    $wasm = Join-Path $folder 'open-3d-viewer_bg.wasm'
    $newest = (Get-SourceFiles | Measure-Object LastWriteTimeUtc -Maximum).Maximum
    if ((Test-Path -LiteralPath $wasm) -and (Get-Item -LiteralPath $wasm).LastWriteTimeUtc -ge $newest) { return }
    Write-DevStatus 'web' 'Building the viewer for the page of the platform...'
    $build = Start-Process -FilePath $cargo -ArgumentList 'build --release --locked --target wasm32-unknown-unknown --bin open-3d-viewer' -WorkingDirectory $projectRoot -NoNewWindow -PassThru -RedirectStandardError (Join-Path $outputRoot 'web.log')
    $null = $build.Handle
    while (!$build.HasExited) {
        if ((Test-Path -LiteralPath $stopFile) -or (Get-SourceStamp) -ne $script:previousStamp) { Stop-Build $build; return }
        Start-Sleep -Seconds 3
    }
    if ($build.ExitCode -eq 0) {
        & wasm-bindgen --target web --no-typescript --out-dir $folder (Join-Path $buildRoot 'wasm32-unknown-unknown/release/open-3d-viewer.wasm')
    }
    if ($build.ExitCode -eq 0 -and $LASTEXITCODE -eq 0) {
        Write-DevStatus 'running' 'Viewer and page are up to date; watching source files.'
    } else {
        Write-DevStatus 'error' 'The viewer for the page failed to build; see target/dev/web.log.'
    }
}

try {
    Set-Location -LiteralPath $projectRoot
    # the compilers leave the computer to whoever works on it
    (Get-Process -Id $PID).PriorityClass = 'BelowNormal'
    $portableRust = Join-Path $projectRoot 'temp/cargo/bin/cargo.exe'
    $portableCompiler = Join-Path $projectRoot 'temp/dev-toolchain/mingw64/bin'
    $usePortable = (Test-Path -LiteralPath $portableRust) -and (Test-Path -LiteralPath (Join-Path $portableCompiler 'gcc.exe'))
    $target = @()
    $targetFolder = ''
    if ($usePortable) {
        $env:CARGO_HOME = Join-Path $projectRoot 'temp/cargo'
        $env:RUSTUP_HOME = Join-Path $projectRoot 'temp/rustup'
        $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
        $env:PATH = "$portableCompiler;$env:PATH"
        $cargo = $portableRust
        $target = @('--target', 'x86_64-pc-windows-gnu')
        $targetFolder = 'x86_64-pc-windows-gnu'
    } else {
        $cargo = (Get-Command cargo -ErrorAction Stop).Source
        # the MSVC toolchain, as the README asks, also where GNU is the default: GNU links a debug
        # build of the viewer many times slower
        if (!$env:RUSTUP_TOOLCHAIN -and ((& rustup toolchain list 2>$null) -match '^stable-x86_64-pc-windows-msvc')) {
            $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc'
        }
    }
    if ($Jobs -gt 0) { $env:CARGO_BUILD_JOBS = [string]$Jobs }
    $builtExe = Join-Path (Join-Path $buildRoot $targetFolder) 'debug/open-3d-viewer.exe'
    $viewerExe = Join-Path $runFolder 'open-3d-viewer.exe'
    # the viewer keeps its open files here and shows what it is a build of in its title
    $env:O3V_DEV_SESSION = $sessionFile
    $branch = (& git -C $projectRoot branch --show-current 2>$null)
    $env:O3V_DEV_LABEL = $(if ($branch) { "dev $branch" } else { 'dev' })
    if ($Model) {
        $modelPath = (Resolve-Path -LiteralPath $Model -ErrorAction Stop).Path
    } elseif (!$Product -and !(Test-Path -LiteralPath $sessionFile)) {
        $modelPath = (Resolve-Path -LiteralPath 'test-models/TestModel.skp' -ErrorAction Stop).Path
    } else {
        $modelPath = ''
    }
    $previousStamp = ''
    while (!(Test-Path -LiteralPath $stopFile)) {
        if ($Web) { Start-Page }
        $stamp = Get-SourceStamp
        if ($stamp -ne $previousStamp) {
            # Wait for the edits to settle; changes during compilation are picked up next.
            while ($previousStamp -and !(Test-Path -LiteralPath $stopFile)) {
                Start-Sleep -Seconds $Quiet
                $settled = Get-SourceStamp
                if ($settled -eq $stamp) { break }
                $stamp = $settled
            }
            if (Test-Path -LiteralPath $stopFile) { break }
            $previousStamp = $stamp
            if ((Get-Item -LiteralPath $projectRoot).PSDrive.Free -lt 4GB) {
                Write-DevStatus 'error' 'Less than 4 GB of disk space is free; not building.'
                if ($Once) { exit 1 }
                continue
            }
            Write-DevStatus 'building' 'Building the latest local UI...'
            $started = Get-Date
            & $cargo build --locked --bin open-3d-viewer @target *> $buildLog
            $buildExitCode = $LASTEXITCODE
            if ($buildExitCode -eq 0) {
                if (!(Close-Viewer)) { break }
                New-Item -ItemType Directory -Path $runFolder -Force | Out-Null
                # another program may run the copy (a second viewer, a screenshot): then the build is
                # there but the viewer cannot be replaced; keep watching instead of stopping
                # Windows holds the file of a viewer that just closed a moment longer: try again for
                # a few seconds before giving up
                $copied = $false
                for ($try = 0; $try -lt 15 -and !$copied; $try++) {
                    try {
                        # GNU builds link the web frame loader beside the executable.
                        $loader = Join-Path (Split-Path -Parent $builtExe) 'WebView2Loader.dll'
                        if (Test-Path -LiteralPath $loader -PathType Leaf) {
                            Copy-Item -LiteralPath $loader -Destination $runFolder -Force -ErrorAction Stop
                        }
                        Copy-Item -LiteralPath $builtExe -Destination $viewerExe -Force -ErrorAction Stop
                        $copied = $true
                    } catch {
                        Start-Sleep -Milliseconds 700
                    }
                }
                if (!$copied) {
                    Write-DevStatus 'error' "Built, but $viewerExe is in use by another program; close it to see the new build."
                    if ($Once) { exit 1 }
                    continue
                }
                # the file of -Model the first time; after that the files the viewer kept open
                $arguments = @()
                if (!$Remote) { $arguments += '--no-remote' }
                if ($Product) { $arguments += @('--product', $Product) }
                if ($modelPath) { $arguments = @(('"' + $modelPath + '"')) + $arguments; $modelPath = '' }
                $viewerProcess = Start-Process -FilePath $viewerExe -ArgumentList $arguments -WorkingDirectory $projectRoot -PassThru -WindowStyle $(if ($script:wasMinimised) { 'Minimized' } else { 'Normal' })
                try { $viewerProcess.PriorityClass = 'Normal' } catch {}
                $seconds = [Math]::Round(((Get-Date) - $started).TotalSeconds)
                Write-DevStatus 'running' "Dev viewer updated after a $seconds s build; watching source files."
                if ($Web) { Build-Web }
            } else {
                $recentOutput = (Get-Content -LiteralPath $buildLog -Tail 60) -join "`n"
                if ($recentOutput -match 'os error 4551|Application Control policy') {
                    Write-DevStatus 'blocked' 'Windows Application Control blocked a build executable; an approved local build environment is required.'
                    exit $buildExitCode
                }
                Write-DevStatus 'error' "Build failed; the previous viewer stays open. See $buildLog"
            }
            if ($Once) { if ($buildExitCode -ne 0) { exit $buildExitCode }; break }
        }
        Start-Sleep -Seconds 1
    }
} finally {
    if (!$Once -and (Test-Path -LiteralPath $stopFile)) {
        # the viewer itself stays open: it may hold work not saved
        Write-DevStatus 'stopped' 'Dev watcher stopped; the viewer stays open.'
    }
    $watchLock.Dispose()
}
