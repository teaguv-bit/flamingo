# Compila ou testa o Flamingo sem deixar a CPU superaquecer: durante o trabalho o
# plano de energia limita o processador a 99% (sem boost) e o cargo usa 6 jobs;
# no fim volta ao valor que estava (mesmo com erro ou interrupcao).
# Uso: .\compilar.ps1            -> cargo test (nucleo em Rust)
#      .\compilar.ps1 -Release   -> npm run tauri build (gera o Flamingo.exe)
#      .\compilar.ps1 -Filtro ini -> cargo test ini
#      .\compilar.ps1 -Debug     -> app de teste (antes do npm run tauri dev)
param([switch]$Release, [switch]$Debug, [string]$Filtro = '')
$ErrorActionPreference = 'Stop'
if (Get-Process -Name larp, victory, darner, gta6, ReVictory-RDNA3, victory-amd, clancy, MiniXS, vodka -ErrorAction SilentlyContinue) {
    throw 'O jogo esta aberto. Feche antes de compilar.'
}
function Get-MaxCpu([string]$Tipo) {
    $linha = powercfg /query SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMAX | Select-String 'Atuais|Current' |
        Select-Object -Index ($(if ($Tipo -eq 'ac') { 0 } else { 1 }))
    [Convert]::ToInt32(($linha -split ':')[-1].Trim(), 16)
}
$ac = Get-MaxCpu ac; $dc = Get-MaxCpu dc
$aqui = Split-Path -Parent $MyInvocation.MyCommand.Path
$log = Join-Path $aqui '.superpowers\compilar.log'
New-Item -ItemType Directory -Force (Split-Path $log) | Out-Null
try {
    powercfg /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMAX 99
    powercfg /setdcvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMAX 99
    powercfg /setactive SCHEME_CURRENT
    "Processador limitado a 99% (era $ac%)."
    $env:CARGO_BUILD_JOBS = '6'
    # O exe nao leva caminhos deste PC (nome do usuario, pastas): o compilador troca por nomes genericos.
    # CARGO_ENCODED_RUSTFLAGS separa os argumentos pelo caractere 0x1f, entao caminhos com espaco funcionam.
    $sep = [char]0x1f
    $env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$aqui=flamingo") -join $sep
    Push-Location $aqui
    try {
        if ($Release) {
            cmd /c "npm run tauri build > `"$log`" 2>&1"
        } elseif ($Debug) {
            cmd /c "npm run build > `"$log`" 2>&1 && cargo build --manifest-path src-tauri\Cargo.toml >> `"$log`" 2>&1"
        } else {
            # Depois dos testes, o assinar.exe de verdade (o cargo test so compila a versao de teste dele):
            # assim ele sempre assina com a versao atual do Cargo.toml.
            cmd /c "cargo test --manifest-path src-tauri\Cargo.toml $Filtro > `"$log`" 2>&1 && cargo build --manifest-path src-tauri\Cargo.toml --example assinar >> `"$log`" 2>&1"
        }
        $codigo = $LASTEXITCODE
    } finally { Pop-Location }
    Get-Content $log | Select-String -Pattern '^error|^test result|FAILED|panicked|Finished|failures:|^test .* \.\.\. ' |
        Select-Object -Last 40 | ForEach-Object { $_.Line }
    if ($codigo -ne 0) { throw "terminou com codigo $codigo (veja $log)" }
    if ($Release) {
        # Trava de privacidade: o exe nao pode levar nada deste PC (nome do usuario, pastas).
        $exe = [IO.Path]::Combine($aqui, "src-tauri", "target", "release", "flamingo.exe")
        $txt = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
        $termos = @($env:USERNAME, $env:USERPROFILE) + @(Get-Content (Join-Path $aqui '.superpowers' | Join-Path -ChildPath 'termos-privados.txt') -ErrorAction SilentlyContinue)
        foreach ($p in $termos) {
            if ($p -and $txt.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                throw "O exe contem '$p'. Nao publique este exe."
            }
        }
        'Exe limpo: nenhum dado deste PC dentro.'
    }
} finally {
    powercfg /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMAX $ac
    powercfg /setdcvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMAX $dc
    powercfg /setactive SCHEME_CURRENT
    "Processador de volta a $ac%."
}
