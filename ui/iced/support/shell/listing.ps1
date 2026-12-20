function global:Get-WeftGitBranchWithGit {
    if (Get-Command git -CommandType Application -ErrorAction SilentlyContinue) {
        $oldExitCode = $global:LASTEXITCODE
        try { & git symbolic-ref --quiet --short HEAD 2>$null }
        finally { $global:LASTEXITCODE = $oldExitCode }
    }
}

# Reading the symbolic HEAD costs a few file lookups, not a new Git process
# for every prompt. A .git file points to the actual HEAD for linked worktrees
# and submodules (its path is relative to the file, not the current directory).
function global:Get-WeftGitBranch {
    if ($PWD.Provider.Name -ne 'FileSystem') { return }
    if ($env:GIT_DIR -or $env:GIT_WORK_TREE -or $env:GIT_COMMON_DIR -or
        $env:GIT_NAMESPACE -or $env:GIT_CEILING_DIRECTORIES -or $env:GIT_DISCOVERY_ACROSS_FILESYSTEM) {
        # Let Git interpret explicit repository/discovery overrides.
        return (Get-WeftGitBranchWithGit)
    }
    for ($directory = [IO.DirectoryInfo]::new($PWD.ProviderPath); $null -ne $directory; $directory = $directory.Parent) {
        $gitDir = [IO.Path]::Combine($directory.FullName, '.git')
        try {
            if ([IO.File]::Exists($gitDir)) {
                if ([IO.FileInfo]::new($gitDir).Length -gt 4096) { return }
                $pointer = [IO.File]::ReadAllText($gitDir).TrimEnd("`r", "`n")
                if (-not $pointer.StartsWith('gitdir: ', [StringComparison]::Ordinal)) { return }
                $gitDir = [IO.Path]::Combine($directory.FullName, $pointer.Substring(8))
            } elseif (-not [IO.Directory]::Exists($gitDir)) {
                # A bare repository has no enclosing .git directory.
                if (-not [IO.File]::Exists([IO.Path]::Combine($directory.FullName, 'HEAD')) -or
                    -not [IO.Directory]::Exists([IO.Path]::Combine($directory.FullName, 'objects')) -or
                    -not [IO.Directory]::Exists([IO.Path]::Combine($directory.FullName, 'refs'))) { continue }
                $gitDir = $directory.FullName
            }
            $head = [IO.Path]::Combine($gitDir, 'HEAD')
            if (-not [IO.File]::Exists($head) -or [IO.FileInfo]::new($head).Length -gt 4096) { return }
            $target = [IO.File]::ReadAllText($head).TrimEnd("`r", "`n")
            $prefix = 'ref: refs/heads/'
            if ($target -eq 'ref: refs/heads/.invalid') {
                # Git's reftable backend uses a placeholder HEAD on disk.
                return (Get-WeftGitBranchWithGit)
            }
            if ($target.StartsWith($prefix, [StringComparison]::Ordinal)) {
                return $target.Substring($prefix.Length) -replace '[\x00-\x1f\x7f]', '?'
            }
            if ($target.StartsWith('ref: ', [StringComparison]::Ordinal)) {
                return (Get-WeftGitBranchWithGit)
            }
            # Detached HEAD never inherits a branch from an outer repository.
            return
        } catch { return }
    }
}

function global:WeftReadOptions {
    if (-not $env:WEFT_SHELL_OPTIONS) { return }
    try {
        $flags = [IO.File]::ReadAllText($env:WEFT_SHELL_OPTIONS).TrimEnd([char]13, [char]10)
    } catch { return }
    if ($flags -cnotmatch '^[01]{8}[012]$') { return }
    $env:WEFT_TERMINAL_CONTEXT = $flags.Substring(0, 1)
    $env:WEFT_LISTING_ICONS = $flags.Substring(1, 1)
    $env:WEFT_PROMPT_USER = $flags.Substring(2, 1)
    $env:WEFT_PROMPT_HOST = $flags.Substring(3, 1)
    $env:WEFT_PROMPT_TIME = $flags.Substring(4, 1)
    $env:WEFT_PROMPT_NODE = $flags.Substring(5, 1)
    $env:WEFT_PROMPT_HIDE_DIRECTORY = $flags.Substring(6, 1)
    $env:WEFT_PROMPT_HIDE_GIT = $flags.Substring(7, 1)
    $env:WEFT_PROMPT_SYMBOL = @('>', '$', ':')[[int]$flags.Substring(8, 1)]
}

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

# Mirror of listing.sh: decorate bare ls, option clusters that include -l,
# and explicit paths. Unrecognized flags fall through to Get-ChildItem.
function global:WeftShortList {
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
function global:WeftLongList {
    WeftList -Long -Plain:($MyInvocation.PipelineLength -gt 1 -or [Console]::IsOutputRedirected) -Paths $args
}

function global:WeftRefreshListing {
    if ($env:WEFT_LISTING_ICONS -eq '1' -and $null -eq $global:WeftListingAliases) {
        $global:WeftListingAliases = @{}
        foreach ($name in @('ls', 'll')) {
            $existing = Get-Alias -Name $name -ErrorAction SilentlyContinue
            if ($existing -and ($existing.Options -band [System.Management.Automation.ScopedItemOptions]::Constant)) {
                continue
            }
            $function = if ($name -eq 'ls') { 'WeftShortList' } else { 'WeftLongList' }
            $options = if ($existing) { $existing.Options } else { [System.Management.Automation.ScopedItemOptions]::None }
            Set-Alias -Scope Global -Name $name -Value $function -Option $options -Force
            $global:WeftListingAliases[$name] = $existing
        }
    } elseif ($env:WEFT_LISTING_ICONS -ne '1' -and $null -ne $global:WeftListingAliases) {
        foreach ($name in $global:WeftListingAliases.Keys) {
            $current = Get-Alias -Name $name -ErrorAction SilentlyContinue
            $expected = if ($name -eq 'ls') { 'WeftShortList' } else { 'WeftLongList' }
            if ($current.Definition -ne $expected) { continue }
            $previous = $global:WeftListingAliases[$name]
            if ($previous) {
                Set-Alias -Scope Global -Name $name -Value $previous.Definition -Option $previous.Options -Force
            } else {
                Remove-Item "Alias:$name" -Force -ErrorAction SilentlyContinue
            }
        }
        $global:WeftListingAliases = $null
    }
}

$global:WeftPromptLines = 0
function global:WeftSetPromptLines([int]$lines) {
    # Set it every time: other prompt hooks can change it behind our back.
    $global:WeftPromptLines = $lines
    try { Set-PSReadLineOption -ExtraPromptLineCount $lines -ErrorAction Stop } catch {}
}

$global:WeftOriginalPrompt = ${function:prompt}
function global:WeftRefreshPromptMode {
    $context = $env:WEFT_TERMINAL_CONTEXT -eq '1'
    if ($context -eq [bool]$global:WeftCustomPromptActive) { return }
    $global:WeftCustomPromptActive = $context
    if (-not $context) {
        WeftSetPromptLines $global:WeftOriginalPromptLines
        if ($global:WeftRestorePoshTransient) {
            try { Enable-PoshTransientPrompt -ErrorAction Stop } catch {}
        }
        $global:WeftRestorePoshTransient = $false
        return
    }
    $global:WeftOriginalPromptLines = 0
    try { $global:WeftOriginalPromptLines = (Get-PSReadLineOption -ErrorAction Stop).ExtraPromptLineCount } catch {}
    # Weft draws its own prompt, so Oh My Posh's transient prompt redraw only
    # breaks PSReadLine: when its prompt fails it sets ExtraPromptLineCount to
    # -1, and the next InvokePrompt throws after clear/cls. Restore defaults.
    try {
        if ((Get-PSReadLineKeyHandler -Key Enter -ErrorAction Stop).Function -eq 'OhMyPoshEnterKeyHandler') {
            Set-PSReadLineKeyHandler -Key Enter -Function AcceptLine
            $global:WeftRestorePoshTransient = $true
        }
        if ((Get-PSReadLineKeyHandler -Key Ctrl+c -ErrorAction Stop).Function -eq 'OhMyPoshCtrlCKeyHandler') {
            Set-PSReadLineKeyHandler -Key Ctrl+c -Function CopyOrCancelLine
            $global:WeftRestorePoshTransient = $true
        }
    } catch {}
}

WeftRefreshListing

function global:prompt {
    WeftReadOptions
    WeftRefreshListing
    WeftRefreshPromptMode
    $uri = $null
    if ($PWD.Provider.Name -eq 'FileSystem') {
        $uri = ([uri]::new($PWD.ProviderPath)).AbsoluteUri.Replace(';', '%3B')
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
    if ($env:WEFT_PROMPT_HIDE_GIT -ne '1') {
        $branch = Get-WeftGitBranch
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

# ConPTY translates the redraw sequence to Ctrl+F12. Leave a user's existing
# binding alone. Only advertise the handler after PSReadLine accepts it.
if ($env:WEFT_REDRAW_READY) {
    try {
        $binding = Get-PSReadLineKeyHandler -Chord 'Ctrl+F12' -ErrorAction Stop
        if (-not $binding) {
            Set-PSReadLineKeyHandler -Chord 'Ctrl+F12' -ScriptBlock {
                $line = $null
                $point = 0
                [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$point)
                if (-not $line) { [Microsoft.PowerShell.PSConsoleReadLine]::InvokePrompt() }
            } -ErrorAction Stop
            [IO.File]::WriteAllText($env:WEFT_REDRAW_READY, 'ready')
        }
    } catch {}
    Remove-Item Env:WEFT_REDRAW_READY -ErrorAction SilentlyContinue
}
