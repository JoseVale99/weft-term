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

$global:WeftOriginalPrompt = ${function:prompt}
function global:prompt {
    if ($env:WEFT_TERMINAL_CONTEXT -ne '1') {
        $previous = & $global:WeftOriginalPrompt
    }
    if ($PWD.Provider.Name -eq 'FileSystem') {
        $uri = ([uri]$PWD.ProviderPath).AbsoluteUri.Replace(';', '%3B')
        [Console]::Write("$([char]27)]7;$uri$([char]7)")
    }
    if ($env:WEFT_TERMINAL_CONTEXT -eq '1') {
        $directory = $PWD.Path -replace '[\x00-\x1f\x7f]', '?'
        $hasContext = $false
        if ($env:WEFT_PROMPT_USER -eq '1') {
            Write-Host "$env:USERNAME  " -ForegroundColor Cyan -NoNewline
            $hasContext = $true
        }
        if ($env:WEFT_PROMPT_HOST -eq '1') {
            Write-Host "$env:COMPUTERNAME  " -ForegroundColor Cyan -NoNewline
            $hasContext = $true
        }
        if ($env:WEFT_PROMPT_HIDE_DIRECTORY -ne '1') {
            Write-Host "$([char]0x25B8) $directory  " -ForegroundColor Cyan -NoNewline
            $hasContext = $true
        }
        if ($env:WEFT_PROMPT_HIDE_GIT -ne '1' -and (Get-Command git -CommandType Application -ErrorAction SilentlyContinue)) {
            $oldExitCode = $global:LASTEXITCODE
            $branch = & git symbolic-ref --quiet --short HEAD 2>$null
            $global:LASTEXITCODE = $oldExitCode
            if ($branch) {
                Write-Host "$([char]0x2442) $branch  " -ForegroundColor Green -NoNewline
                $hasContext = $true
            }
        }
        if ($env:WEFT_PROMPT_TIME -eq '1') {
            Write-Host (Get-Date -Format 'HH:mm') -NoNewline
            $hasContext = $true
        }
        if ($env:WEFT_PROMPT_NODE -eq '1') {
            $node = Get-Command node -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($node) {
                $oldExitCode = $global:LASTEXITCODE
                $version = & $node.Source --version 2>$null
                $global:LASTEXITCODE = $oldExitCode
                if ($version -match '^v[0-9]+\.[0-9]+\.[0-9]+$') {
                    Write-Host "  Node $version" -NoNewline
                    $hasContext = $true
                }
            }
        }
        if ($hasContext) { Write-Host }
        return "$env:WEFT_PROMPT_SYMBOL "
    }
    $previous
}
