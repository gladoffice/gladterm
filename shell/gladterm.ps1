# GladTerm passes this text to PowerShell after your profile has run.
& {
    if ($global:__gladterm) { return }
    $global:__gladterm = @{ Prompt = $function:prompt; Command = -1 }
    function global:prompt {
        $ok = $?
        $code = $global:LASTEXITCODE
        $escape = [char]27
        $end = "$escape\"
        $out = ''
        # Mark the end of the last command, the folder and the start of the prompt.
        $last = Get-History -Count 1
        if ($global:__gladterm.Command -ge 0 -and $last -and $last.Id -ne $global:__gladterm.Command) {
            $status = if ($ok) { 0 } elseif ($code) { $code } else { 1 }
            $out += "$escape]133;D;$status$end"
        }
        $global:__gladterm.Command = if ($last) { $last.Id } else { 0 }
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
        $out += "$escape]133;A$end"
        $global:LASTEXITCODE = $code
        # The original prompt can look at $? itself.
        if (-not $ok) { Write-Error 'x' -ErrorAction Ignore }
        $text = & $global:__gladterm.Prompt
        $global:LASTEXITCODE = $code
        "$out$text$escape]133;B$end"
    }
}
