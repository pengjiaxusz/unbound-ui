#Requires -Version 7.0

# 解析能构建 WinUI 3 参考宿主的 dotnet：必须带 .NET 8+ SDK，只有 runtime 的 muxer 不算。
# 成功时只向 stdout 打印 dotnet.exe 的绝对路径；失败时向 stderr 打印可照做的建议并返回非零。
# _parity-build 用它的 stdout 作为实际构建命令，杜绝回退到空壳 dotnet 后的含糊报错。
# 候选顺序与 doctor.d/20-dotnet-sdk.ps1 一致：DOTNET_ROOT、当前 PATH、用户 PATH、机器 PATH。

$ErrorActionPreference = 'Stop'
$minMajor = 8

function Test-SdkHost {
    param([string]$Exe)

    if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
        return $false
    }
    try {
        foreach ($line in @(& $Exe --list-sdks 2>$null)) {
            $version = ($line -split '\s+')[0]
            if ($version -match '^\d+\.\d+\.\d+$' -and [int]($version.Split('.')[0]) -ge $minMajor) {
                return $true
            }
        }
    } catch {
        return $false
    }
    return $false
}

# 去重时保留首次出现的路径：顺序本身就是优先级
$ordered = [System.Collections.Generic.List[string]]::new()
function Add-Candidate {
    param([string]$Path)

    if (-not $Path) {
        return
    }
    try {
        $full = (Resolve-Path -LiteralPath $Path -ErrorAction Stop).Path
    } catch {
        return
    }
    if (-not $ordered.Contains($full)) {
        $ordered.Add($full)
    }
}

if ($env:DOTNET_ROOT) {
    if (Test-Path -LiteralPath $env:DOTNET_ROOT -PathType Leaf) {
        Add-Candidate $env:DOTNET_ROOT
    } else {
        Add-Candidate (Join-Path $env:DOTNET_ROOT 'dotnet.exe')
    }
}
foreach ($resolved in @(Get-Command dotnet -All -ErrorAction SilentlyContinue)) {
    Add-Candidate $resolved.Source
}
$dirs = @(
    ($env:PATH -split ';')
    ([Environment]::GetEnvironmentVariable('Path', 'User') -split ';')
    ([Environment]::GetEnvironmentVariable('Path', 'Machine') -split ';')
) | Where-Object { $_ } | Select-Object -Unique
foreach ($dir in $dirs) {
    Add-Candidate (Join-Path $dir 'dotnet.exe')
}

foreach ($exe in $ordered) {
    if (Test-SdkHost $exe) {
        Write-Output $exe
        exit 0
    }
}

# 失败时给出可以直接照做的步骤，而不是把 dotnet muxer 的原始歧义报错丢给用户
$effective = if ($ordered.Count -gt 0) { $ordered[0] } else { '<none>' }
$message = @'
[parity] No .NET {0}+ SDK found (effective dotnet: {1}).
  tools/winui-reference needs the SDK, not just the runtime; plain `dotnet build` degrades
  to "No .NET SDKs were found" before compiling any source.
  Fix (pick one):
    winget install Microsoft.DotNet.SDK.8
    scoop install dotnet8-sdk
    https://aka.ms/dotnet/download
  If an SDK is already installed but not picked up, set DOTNET_ROOT to its root directory
  (the directory containing dotnet.exe), or put that directory ahead of C:\Program Files\dotnet on PATH.
  Verify with: just doctor
'@ -f $minMajor, $effective
[Console]::Error.WriteLine($message)
exit 1
