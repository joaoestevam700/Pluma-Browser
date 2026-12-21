# Instalador do Pluma. Não precisa de administrador: copia o programa para a sua pasta de
# programas (%LOCALAPPDATA%\Programs\Pluma), cria os atalhos e registra a entrada em
# "Aplicativos instalados" do Windows. Para atualizar, rode de novo com a versão nova.
# Com -Desinstalar ele remove tudo isso (e pergunta se você quer apagar também os seus dados).
param([switch]$Desinstalar)

$ErrorActionPreference = 'Stop'

$aqui     = $PSScriptRoot.TrimEnd('\')
$destino  = Join-Path $env:LOCALAPPDATA 'Programs\Pluma'
$dados    = Join-Path $env:LOCALAPPDATA 'Pluma'
$menu     = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Pluma.lnk'
$area     = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Pluma.lnk'
$chave    = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Pluma'
$exe      = Join-Path $destino 'pluma.exe'
$script:semPausa = $false

function Perguntar($texto, $padraoSim) {
    $sufixo = if ($padraoSim) { '(S/n)' } else { '(s/N)' }
    $resposta = (Read-Host "$texto $sufixo").Trim().ToLower()
    if ($resposta -eq '') { return $padraoSim }
    return ($resposta -eq 's' -or $resposta -eq 'sim')
}

function Exigir-Pluma-Fechado {
    while (Get-Process -Name 'pluma' -ErrorAction SilentlyContinue) {
        Write-Host ''
        Write-Host 'O Pluma está aberto. Feche todas as janelas dele e depois continue.'
        if (-not (Perguntar 'Já fechou? Tentar de novo?' $true)) { throw 'Operação cancelada: o Pluma continuava aberto.' }
    }
}

function Criar-Atalho($caminho, $alvo) {
    $shell = New-Object -ComObject WScript.Shell
    $atalho = $shell.CreateShortcut($caminho)
    $atalho.TargetPath = $alvo
    $atalho.WorkingDirectory = Split-Path -Parent $alvo
    $atalho.IconLocation = "$alvo,0"
    $atalho.Description = 'Pluma, navegador leve'
    $atalho.Save()
}

function Instalar {
    if ($aqui -ieq $destino.TrimEnd('\')) {
        throw ('Este instalador já está na pasta onde o Pluma fica instalado. Para atualizar, extraia o .zip novo ' +
               'e rode o instalador de dentro da pasta extraída.')
    }
    if (-not (Test-Path -LiteralPath (Join-Path $aqui 'pluma.exe'))) {
        throw ('Não encontrei o pluma.exe ao lado deste instalador. Extraia o arquivo .zip inteiro ' +
               '(botão direito, "Extrair tudo") e rode o instalador de dentro da pasta extraída.')
    }
    Exigir-Pluma-Fechado

    Write-Host "Instalando em $destino ..."
    New-Item -ItemType Directory -Force -Path $destino | Out-Null
    Copy-Item -LiteralPath (Join-Path $aqui 'pluma.exe') -Destination $destino -Force
    foreach ($nome in 'LEIA-ME.md', 'Instalar-Pluma.ps1', 'Desinstalar-Pluma.bat') {
        $origem = Join-Path $aqui $nome
        if (Test-Path -LiteralPath $origem) {
            if ($origem -ne (Join-Path $destino $nome)) { Copy-Item -LiteralPath $origem -Destination $destino -Force }
        }
    }
    # as listas de bloqueio que vêm junto: troca a pasta inteira, para não sobrar lista antiga
    $listasOrigem  = Join-Path $aqui 'listas'
    $listasDestino = Join-Path $destino 'listas'
    if ((Test-Path -LiteralPath $listasOrigem) -and ($listasOrigem -ne $listasDestino)) {
        if (Test-Path -LiteralPath $listasDestino) { Remove-Item -LiteralPath $listasDestino -Recurse -Force }
        Copy-Item -LiteralPath $listasOrigem -Destination $listasDestino -Recurse -Force
    }

    Criar-Atalho $menu $exe
    Write-Host 'Atalho criado no menu Iniciar.'
    if (Perguntar 'Criar também um atalho na Área de Trabalho?' $true) {
        Criar-Atalho $area $exe
        Write-Host 'Atalho criado na Área de Trabalho.'
    }

    # entrada em Configurações > Aplicativos > Aplicativos instalados
    $tamanho = (Get-ChildItem -LiteralPath $destino -Recurse -File | Measure-Object -Property Length -Sum).Sum
    New-Item -Path $chave -Force | Out-Null
    $comando = 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "' + (Join-Path $destino 'Instalar-Pluma.ps1') + '" -Desinstalar'
    Set-ItemProperty -Path $chave -Name 'DisplayName'     -Value 'Pluma'
    Set-ItemProperty -Path $chave -Name 'Publisher'       -Value 'Pluma'
    Set-ItemProperty -Path $chave -Name 'DisplayIcon'     -Value $exe
    Set-ItemProperty -Path $chave -Name 'InstallLocation' -Value $destino
    Set-ItemProperty -Path $chave -Name 'UninstallString' -Value $comando
    Set-ItemProperty -Path $chave -Name 'EstimatedSize'   -Value ([int]($tamanho / 1KB)) -Type DWord
    Set-ItemProperty -Path $chave -Name 'NoModify'        -Value 1 -Type DWord
    Set-ItemProperty -Path $chave -Name 'NoRepair'        -Value 1 -Type DWord

    Write-Host ''
    Write-Host 'Pronto! O Pluma está instalado. Seus favoritos, histórico e configurações ficam guardados'
    Write-Host "em $dados e não são apagados quando você atualiza."
    if (Perguntar 'Abrir o Pluma agora?' $true) { Start-Process -FilePath $exe }
}

function Remover {
    # rodando de dentro da pasta instalada, o script se copia para fora para poder apagá-la
    if ($aqui -ieq $destino.TrimEnd('\')) {
        $copia = Join-Path $env:TEMP 'Desinstalar-Pluma.ps1'
        Copy-Item -LiteralPath $PSCommandPath -Destination $copia -Force
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $copia -Desinstalar
        $script:semPausa = $true
        return
    }
    Set-Location -LiteralPath $env:TEMP
    Exigir-Pluma-Fechado
    Write-Host 'Removendo o Pluma ...'
    foreach ($atalho in $menu, $area) {
        if (Test-Path -LiteralPath $atalho) { Remove-Item -LiteralPath $atalho -Force }
    }
    if (Test-Path -LiteralPath $destino) { Remove-Item -LiteralPath $destino -Recurse -Force }
    if (Test-Path -Path $chave) { Remove-Item -Path $chave -Recurse -Force }
    Write-Host 'Programa e atalhos removidos.'
    if (Test-Path -LiteralPath $dados) {
        if (Perguntar "Apagar também os seus favoritos, histórico e configurações (pasta $dados)?" $false) {
            try {
                Remove-Item -LiteralPath $dados -Recurse -Force
                Write-Host 'Dados apagados.'
            } catch {
                Write-Host "Não consegui apagar tudo agora ($($_.Exception.Message)). Reinicie o computador e apague a pasta $dados."
            }
        } else {
            Write-Host "Seus dados continuam em $dados."
        }
    }
}

try {
    if ($Desinstalar) { Remover } else { Instalar }
} catch {
    Write-Host ''
    Write-Host ('Não deu certo: ' + $_.Exception.Message) -ForegroundColor Red
    Write-Host 'Se precisar de ajuda, tire uma foto desta tela.'
} finally {
    if (-not $script:semPausa) {
        Write-Host ''
        [void](Read-Host 'Pressione Enter para fechar')
    }
}
