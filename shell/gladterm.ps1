# GladTerm passes this text to PowerShell after your profile has run.
& {
    if ($global:__gladterm) { return }
    $global:__gladterm = @{
        Prompt = $function:prompt
        # PSReadLine reads the line. Without it nothing tells when a command
        # starts, so no prompt has a mark either.
        Read = $function:PSConsoleHostReadLine
        Runs = $false
        # Marks in the output of a command do not have it.
        Key = ';gladterm=' + [guid]::NewGuid().ToString('N')
    }
    function global:prompt {
        $ok = $?
        $code = $global:LASTEXITCODE
        $escape = [char]27
        $end = "$escape\"
        $out = ''
        # Mark the end of the last command, the folder and the start of the prompt.
        if ($global:__gladterm.Runs) {
            $global:__gladterm.Runs = $false
            $status = if ($ok) { 0 } elseif ($code) { $code } else { 1 }
            $out += "$escape]133;D;$status$($global:__gladterm.Key)$end"
        }
        $place = $executionContext.SessionState.Path.CurrentLocation
        if ($place.Provider.Name -eq 'FileSystem') {
            $folder = $place.ProviderPath
            # Programs of the system see this folder. PowerShell keeps its own.
            try { [Environment]::CurrentDirectory = $folder } catch { }
            if ($folder -match '^[A-Za-z]:') {
                $path = ($folder -replace '\\', '/').Split('/') | ForEach-Object { [Uri]::EscapeDataString($_) }
                $path = ($path -join '/') -replace '^([A-Za-z])%3A', '$1:'
                $out += "$escape]7;file://$env:COMPUTERNAME/$path$end"
            }
        }
        $after = ''
        if ($global:__gladterm.Read) {
            $out += "$escape]133;A$($global:__gladterm.Key)$end"
            $after = "$escape]133;B$end"
        }
        $global:LASTEXITCODE = $code
        # The original prompt can look at $? itself.
        if (-not $ok) { Write-Error 'x' -ErrorAction Ignore }
        $text = & $global:__gladterm.Prompt
        $global:LASTEXITCODE = $code
        "$out$text$after"
    }
    if ($global:__gladterm.Read) {
        function global:PSConsoleHostReadLine {
            $line = & $global:__gladterm.Read
            if ("$line".Trim()) {
                $global:__gladterm.Runs = $true
                [Console]::Write([char]27 + ']133;C' + $global:__gladterm.Key + [char]27 + '\')
            }
            $line
        }
    }
}
