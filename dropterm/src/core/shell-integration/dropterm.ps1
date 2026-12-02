# DropTerm shell integration, PowerShell half: the OSC 133 prompt/command marks and the OSC 7
# cwd report, from PowerShell's own prompt function and PSReadLine's read line. DropTerm starts
# PowerShell with this file dot-sourced on its -Command line, after the user's profiles; nothing
# here edits a profile. The setting shell_integration turns it off.
$__droptermEsc = [char]27
$__droptermBel = [char]7
function __dropterm_prompt_marks([int]$code) {
    # The finished command's exit code (D), the prompt mark (A), and the cwd as a file:// URL
    # (percent escapes for the two bytes a URL must not carry), in that order.
    Write-Host -NoNewline "$__droptermEsc]133;D;$code$__droptermBel"
    Write-Host -NoNewline "$__droptermEsc]133;A$__droptermBel"
    $__droptermPath = $PWD.Path.Replace('\', '/').Replace('%', '%25').Replace(' ', '%20')
    Write-Host -NoNewline "$__droptermEsc]7;file://$env:COMPUTERNAME$__droptermPath$__droptermBel"
}
$__droptermUserPrompt = ${function:prompt}   # the user's own prompt, kept
function global:prompt {
    $code = if ($null -ne $LASTEXITCODE) { $LASTEXITCODE } elseif ($?) { 0 } else { 1 }
    __dropterm_prompt_marks $code
    if ($__droptermUserPrompt) { & $__droptermUserPrompt } else { "PS $PWD> " }
}
# The command mark (C), once the line is accepted and before it runs. Only where PSReadLine
# loads: a shell without it keeps its own reader.
$__droptermUserReadLine = ${function:PSConsoleHostReadLine}
Import-Module PSReadLine -ErrorAction SilentlyContinue | Out-Null
if (Get-Command PSConsoleHostReadLine -ErrorAction SilentlyContinue) {
    function global:PSConsoleHostReadLine {
        $line = if ($__droptermUserReadLine) { & $__droptermUserReadLine } else {
            [Microsoft.PowerShell.PSConsoleReadLine]::ReadLine($host.Runspace, $ExecutionContext) }
        $global:LASTEXITCODE = $null   # only a native command sets it again
        Write-Host -NoNewline "$__droptermEsc]133;C$__droptermBel"
        $line
    }
}
