# MonkeyShell shell integration for PowerShell (pwsh 7 and Windows PowerShell 5.1).
# Emits OSC 133 prompt marks (A, B, C, D;exit-code) and OSC 7 with the current
# directory as a file:// URL. MonkeyShell loads it with -NoExit -EncodedCommand
# after your profile, so it wraps your prompt without editing any profile.
if ($global:__MonkeyShellIntegration) { return }
$global:__MonkeyShellIntegration = $true
$global:__MonkeyShellStarted = $false
$global:__MonkeyShellPrompt = $function:prompt

function global:prompt {
    $succeeded = $?
    $lastExit = $global:LASTEXITCODE
    $esc = [char]27
    $bel = [char]7
    $out = ''
    if ($global:__MonkeyShellStarted) {
        $code = 0
        if (-not $succeeded) {
            $code = 1
            if ($lastExit -is [int] -and $lastExit -ne 0) { $code = $lastExit }
        }
        $out += "$esc]133;D;$code$bel"
    }
    $global:__MonkeyShellStarted = $true
    $out += "$esc]133;A$bel"
    try {
        $location = $ExecutionContext.SessionState.Path.CurrentLocation
        if ($location.Provider.Name -eq 'FileSystem') {
            $uri = ([System.Uri]$location.ProviderPath).AbsoluteUri
            $out += "$esc]7;$uri$bel"
        }
    } catch { }
    $original = ''
    if ($global:__MonkeyShellPrompt) { $original = [string](& $global:__MonkeyShellPrompt) }
    $out += $original
    $out += "$esc]133;B$bel"
    $global:LASTEXITCODE = $lastExit
    $out
}

if (Get-Module -Name PSReadLine) {
    $global:__MonkeyShellReadLine = $function:PSConsoleHostReadLine
    if ($global:__MonkeyShellReadLine) {
        function global:PSConsoleHostReadLine {
            $line = $global:__MonkeyShellReadLine.Invoke()
            [Console]::Out.Write("$([char]27)]133;C$([char]7)")
            $line
        }
    }
}
