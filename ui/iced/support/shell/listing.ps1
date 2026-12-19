function global:WeftList {
    param([switch]$Long, [switch]$Plain, [object[]]$Paths)
    $items = Get-ChildItem -Force @Paths
    if ($Plain) {
        $items
        return
    }
    $name = @{
        Label = 'Name'
        Expression = {
            $icon = if ($_.PSIsContainer) { [char]::ConvertFromUtf32(0x1F4C1) } else { [char]::ConvertFromUtf32(0x1F4C4) }
            "$icon " + ($_.Name -replace '[\x00-\x1f\x7f]', '?')
        }
    }
    if ($Long) {
        $items | Format-Table Mode, LastWriteTime, Length, $name -AutoSize
    } else {
        $items | Format-Table $name -HideTableHeaders
    }
}

if ($env:WEFT_LISTING_ICONS -eq '1') {
    Remove-Item Alias:ls, Alias:ll -Force -ErrorAction SilentlyContinue
    # Mirror of listing.sh: decorate bare ls, option clusters that include -l,
    # and explicit paths. Unrecognized flags fall through to Get-ChildItem.
    function global:ls {
        $plain = $MyInvocation.PipelineLength -gt 1 -or [Console]::IsOutputRedirected
        $long = $false
        $known = $true
        $paths = @()
        foreach ($arg in $args) {
            $flag = "$arg"
            if ($flag -match '^--format=(long|verbose)$') {
                $long = $true
            } elseif ($flag -match '^--format=') {
                $known = $false
            } elseif ($flag -match '^-\w*l\w*$') {
                $long = $true
            } elseif ($flag -match '^-') {
                $known = $false
            } else {
                $paths += $arg
            }
        }
        if ($known) {
            WeftList -Long:$long -Plain:$plain -Paths $paths
            return
        }
        Get-ChildItem @args
    }
    function global:ll {
        WeftList -Long -Plain:($MyInvocation.PipelineLength -gt 1 -or [Console]::IsOutputRedirected) -Paths $args
    }
}

$global:WeftPromptLines = 0
function global:WeftSetPromptLines([int]$lines) {
    # Set it every time: other prompt hooks can change it behind our back.
    $global:WeftPromptLines = $lines
    try { Set-PSReadLineOption -ExtraPromptLineCount $lines -ErrorAction Stop } catch {}
}

$global:WeftOriginalPrompt = ${function:prompt}
if ($env:WEFT_TERMINAL_CONTEXT -eq '1') {
    # Weft draws its own prompt, so Oh My Posh's transient prompt redraw only
    # breaks PSReadLine: when its prompt fails it sets ExtraPromptLineCount to
    # -1, and the next InvokePrompt throws after clear/cls. Restore defaults.
    try {
        if ((Get-PSReadLineKeyHandler -Key Enter -ErrorAction Stop).Function -eq 'OhMyPoshEnterKeyHandler') {
            Set-PSReadLineKeyHandler -Key Enter -Function AcceptLine
        }
        if ((Get-PSReadLineKeyHandler -Key Ctrl+c -ErrorAction Stop).Function -eq 'OhMyPoshCtrlCKeyHandler') {
            Set-PSReadLineKeyHandler -Key Ctrl+c -Function CopyOrCancelLine
        }
    } catch {}
}
function global:prompt {
    $uri = $null
    if ($PWD.Provider.Name -eq 'FileSystem') {
        $uri = ([uri]$PWD.ProviderPath).AbsoluteUri.Replace(';', '%3B')
    }
    if ($env:WEFT_TERMINAL_CONTEXT -ne '1') {
        $previous = & $global:WeftOriginalPrompt
        if ($uri) { [Console]::Write("$([char]27)]7;$uri$([char]7)") }
        return $previous
    }
    if ($uri) { [Console]::Write("$([char]27)]7;$uri$([char]7)") }
    # Return the whole prompt as one string: PSReadLine measures only what the
    # prompt returns, so Write-Host here made it miscount rows and InvokePrompt
    # crashed after clear/cls. ExtraPromptLineCount tells it about the 2 lines.
    $esc = [char]27
    $cyan = ''
    $green = ''
    $reset = ''
    if ($Host.UI.SupportsVirtualTerminal) {
        $cyan = "$esc[36m"
        $green = "$esc[32m"
        $reset = "$esc[0m"
    }
    $line = ''
    if ($env:WEFT_PROMPT_USER -eq '1') {
        $line += "$cyan$env:USERNAME  $reset"
    }
    if ($env:WEFT_PROMPT_HOST -eq '1') {
        $line += "$cyan$env:COMPUTERNAME  $reset"
    }
    if ($env:WEFT_PROMPT_HIDE_DIRECTORY -ne '1') {
        $directory = $PWD.Path -replace '[\x00-\x1f\x7f]', '?'
        $line += "$cyan$([char]0x25B8) $directory  $reset"
    }
    if ($env:WEFT_PROMPT_HIDE_GIT -ne '1' -and (Get-Command git -CommandType Application -ErrorAction SilentlyContinue)) {
        $oldExitCode = $global:LASTEXITCODE
        $branch = & git symbolic-ref --quiet --short HEAD 2>$null
        $global:LASTEXITCODE = $oldExitCode
        if ($branch) {
            $line += "$green$([char]0x2442) $branch  $reset"
        }
    }
    if ($env:WEFT_PROMPT_TIME -eq '1') {
        $line += Get-Date -Format 'HH:mm'
    }
    if ($env:WEFT_PROMPT_NODE -eq '1') {
        $node = Get-Command node -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($node) {
            $oldExitCode = $global:LASTEXITCODE
            $version = & $node.Source --version 2>$null
            $global:LASTEXITCODE = $oldExitCode
            if ($version -match '^v[0-9]+\.[0-9]+\.[0-9]+$') {
                $line += "  Node $version"
            }
        }
    }
    $symbol = "$env:WEFT_PROMPT_SYMBOL "
    if (-not $line) {
        WeftSetPromptLines 0
        return $symbol
    }
    WeftSetPromptLines 1
    return "$($line.TrimEnd())$reset`n$symbol"
}
