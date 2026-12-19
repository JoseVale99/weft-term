# Smoke the startup hook without relying on Windows-specific profile setup.
$ErrorActionPreference = 'Stop'
$env:WEFT_TERMINAL_CONTEXT = '0'
$env:WEFT_LISTING_ICONS = '0'
function global:prompt { 'profile prompt> ' }
. (Join-Path $PSScriptRoot '../ui/iced/support/shell/listing.ps1')

function Assert-Branch([string]$Expected) {
    [string]$actual = Get-WeftGitBranch
    if ("$actual" -cne "$Expected") {
        throw "Expected branch '$Expected' in '$PWD'; got '$actual'."
    }
}
function Invoke-FixtureGit {
    & git @args
    if ($LASTEXITCODE -ne 0) { throw "Fixture setup failed: git $args" }
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('weft-prompt-' + [guid]::NewGuid())
$repo = Join-Path $root 'repo space'
$nested = Join-Path $repo 'nested'
$worktree = Join-Path $root 'work tree'
$bare = Join-Path $root 'bare'
$reftable = Join-Path $root 'reftable'
[void][IO.Directory]::CreateDirectory($nested)
Push-Location $root
try {
    Assert-Branch ''
    Invoke-FixtureGit init -q -b start $repo
    Set-Location -LiteralPath $nested
    $global:LASTEXITCODE = 42
    Assert-Branch 'start'
    if ($LASTEXITCODE -ne 42) { throw 'Branch lookup changed the shell exit status.' }
    if ($env:OS -eq 'Windows_NT' -and (prompt) -cne 'profile prompt> ') {
        throw 'Weft replaced the existing profile prompt.'
    }

    Invoke-FixtureGit -C $repo -c user.name=Weft -c user.email=weft@example.test commit --allow-empty -qm fixture
    Invoke-FixtureGit -C $repo branch -m topic/startup
    Assert-Branch 'topic/startup'

    if ($env:OS -eq 'Windows_NT') {
        $env:WEFT_TERMINAL_CONTEXT = '1'
        $env:WEFT_PROMPT_HIDE_GIT = '0'
        $env:WEFT_PROMPT_SYMBOL = '>'
        if ((prompt) -notlike '*topic/startup*') { throw 'Integrated prompt omitted its Git branch.' }
        $env:WEFT_PROMPT_HIDE_GIT = '1'
        if ((prompt) -like '*topic/startup*') { throw 'Integrated prompt ignored hiding the Git branch.' }

        # A Windows PowerShell built-in alias can carry the AllScope option.
        # Saving appearance must preserve it when installing and restoring ls.
        $fixtureAlias = Get-Alias ls -ErrorAction SilentlyContinue
        $fixtureOptions = if ($fixtureAlias) { $fixtureAlias.Options } else { [System.Management.Automation.ScopedItemOptions]::None }
        Set-Alias -Scope Global -Name ls -Value Get-Location -Option $fixtureOptions -Force
        $env:WEFT_SHELL_OPTIONS = Join-Path $root 'shell-options'
        try {
            [IO.File]::WriteAllText($env:WEFT_SHELL_OPTIONS, '110000111')
            if ((prompt) -cne '$ ' -or (Get-Alias ls).Definition -ne 'WeftShortList') {
                throw 'Saving appearance did not update the prompt and list alias in this session.'
            }
            if ((Get-Alias ls).Options -ne $fixtureOptions) { throw 'Weft changed the ls alias options.' }
            [IO.File]::WriteAllText($env:WEFT_SHELL_OPTIONS, '100000112')
            if ((prompt) -cne ': ' -or (Get-Alias ls).Definition -ne 'Get-Location' -or
                (Get-Alias ls).Options -ne $fixtureOptions) {
                throw 'Disabling listing icons did not restore the original alias.'
            }
        } finally { Remove-Item Env:WEFT_SHELL_OPTIONS }
    }

    Invoke-FixtureGit -C $repo worktree add -qb test/worktree $worktree
    Set-Location -LiteralPath $worktree
    Assert-Branch 'test/worktree'
    Invoke-FixtureGit checkout -q --detach
    Assert-Branch ''

    Invoke-FixtureGit init --bare -qb test/bare $bare
    Set-Location -LiteralPath $bare
    Assert-Branch 'test/bare'
    Set-Location -LiteralPath $root
    $env:GIT_DIR = $bare
    $global:LASTEXITCODE = 42
    try {
        Assert-Branch 'test/bare'
        if ($LASTEXITCODE -ne 42) { throw 'Git fallback changed the shell exit status.' }
    } finally { Remove-Item Env:GIT_DIR }

    # The placeholder used by newer Git requires the normal Git fallback.
    $supportsReftable = $false
    try {
        & git init -qb test/reftable --ref-format=reftable $reftable 2>$null
        $supportsReftable = $LASTEXITCODE -eq 0
    } catch {}
    if ($supportsReftable) {
        Set-Location -LiteralPath $reftable
        Assert-Branch 'test/reftable'
    }
} finally {
    Pop-Location
    Remove-Item -LiteralPath $root -Recurse -Force
}
Write-Output 'PowerShell prompt tests passed.'
