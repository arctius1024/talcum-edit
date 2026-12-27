# Installs Talcum with the given installer, starts it with a small project, types,
# opens a second project by starting it again, closes it right after typing and checks
# that everything was saved. Screenshots go to the second argument.
param([string]$Installer, [string]$Out)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
New-Item -ItemType Directory -Force $Out | Out-Null

function New-Project($name) {
    $dir = Join-Path ([IO.Path]::GetTempPath()) "talcum smoke/$name"
    New-Item -ItemType Directory -Force "$dir/scenes" | Out-Null
    Set-Content "$dir/talcum.json" ('{"version":1,"title":"' + $name + '","chapters":[{"id":"c1","title":"Chapter 1","scenes":[{"id":"s1","title":"Opening","file":"s1.md"}]}]}')
    Set-Content "$dir/scenes/s1.md" "The hoouse stood on a hill."
    (Resolve-Path $dir).Path
}

function Save-Screen($name) {
    $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object Drawing.Bitmap $area.Width, $area.Height
    $graphics = [Drawing.Graphics]::FromImage($image)
    $graphics.CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
    $image.Save((Join-Path (Resolve-Path $Out) "$name.png"))
}

function Send-Text($keys) { [Windows.Forms.SendKeys]::SendWait($keys) }

function Assert-Saved($project, $text) {
    $scene = Get-Content -Raw "$project/scenes/s1.md"
    Write-Host "$project`: $scene"
    if (-not $scene.Contains($text)) { throw "'$text' was not saved in $project" }
}

function Wait-Title($app, $title) {
    foreach ($i in 1..60) {
        $app.Refresh()
        if ($app.HasExited) { throw "Talcum ended with code $($app.ExitCode)" }
        if ($app.MainWindowTitle.StartsWith($title)) { Start-Sleep 3; return }
        Start-Sleep 1
    }
    Save-Screen "failed"
    throw "The window is called '$($app.MainWindowTitle)', not '$title'"
}

$first = New-Project "First Book"
$second = New-Project "Second Book"

$setup = Start-Process $Installer "/S" -Wait -PassThru
if ($setup.ExitCode -ne 0) { throw "The installer failed with code $($setup.ExitCode)" }
$exe = Join-Path $env:LOCALAPPDATA "Talcum/talcum.exe"

$app = Start-Process $exe "`"$first`"" -PassThru
Wait-Title $app "First Book"
Save-Screen "1-started"
Send-Text "^{END}Then she wrote this. "
Save-Screen "2-typed"

# Starting it again must hand over to the running one, which saves what is open first.
$again = Start-Process $exe "`"$second\talcum.json`"" -PassThru
if (-not $again.WaitForExit(20000)) { throw "A second Talcum is running" }
Wait-Title $app "Second Book"
Save-Screen "3-second-project"
Assert-Saved $first "Then she wrote this."

Send-Text "^{END}The last words. "
Send-Text "%{F4}"
if (-not $app.WaitForExit(20000)) { Save-Screen "failed"; throw "Talcum did not close" }
Assert-Saved $second "The last words."

# Removing Talcum leaves the projects alone.
Start-Process (Join-Path $env:LOCALAPPDATA "Talcum/uninstall.exe") "/S" -Wait
foreach ($i in 1..30) { if (Test-Path $exe) { Start-Sleep 1 } }
if (Test-Path $exe) { throw "Talcum was not removed" }
Assert-Saved $second "The last words."
