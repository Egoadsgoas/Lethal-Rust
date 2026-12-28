[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

# Only this separately verified first-party alpha client and launcher are invoked.
# No external downloader, game extractor, installer, script-evaluation or Steam identity changes.
$root = (Get-Item -LiteralPath $PSScriptRoot).FullName
$launcher = Join-Path $root 'launcher.exe'
$client = Join-Path $root 'lre_ship_client.exe'
$launcherHash = '80371EFB677BAF1C62B683FA0ED412021344C8AE4923BBB73D286944286BE6B9'
$clientHash = '921D1FC293792994F38F63835A7D461ACDC74CEC22D255352C43C53318D709EC'
$expectedProfile = 'v81-local-fingerprint-874a3f9e68a6'

function Confirm-Binary([string]$Path, [string]$Expected) {
    $file = Get-Item -LiteralPath $Path
    if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Not an ordinary package executable / Необычный путь к EXE.'
    }
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -cne $Expected) {
        throw 'Package hash mismatch. Refusing launch / Контрольная сумма EXE не совпала. Запуск запрещён.'
    }
}

function Select-LocalPath([bool]$FileMode) {
    try {
        Add-Type -AssemblyName System.Windows.Forms
        if ($FileMode) {
            $dialog = New-Object System.Windows.Forms.OpenFileDialog
            $dialog.Title = 'Select local export manifest / Выберите манифест локального экспорта'
            $dialog.Filter = 'JSON manifest (*.json)|*.json'
            $dialog.CheckFileExists = $true
            $dialog.Multiselect = $false
        } else {
            $dialog = New-Object System.Windows.Forms.FolderBrowserDialog
            $dialog.Description = 'Select a local folder / Выберите локальную папку'
            $dialog.ShowNewFolderButton = $false
        }
        try {
            if ($dialog.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
                if ($FileMode) { return [string]$dialog.FileName }
                return [string]$dialog.SelectedPath
            }
        } finally { $dialog.Dispose() }
    } catch {
        Write-Host 'Folder picker unavailable. Enter the path manually / Диалог недоступен. Введите путь вручную.'
    }
    return $null
}

function Read-AbsolutePath([string]$Prompt, [string]$Default = '', [bool]$FileMode = $false) {
    while ($true) {
        $raw = Read-Host ($Prompt + ', B = browse / обзор')
        if ($raw -ieq 'B') {
            $raw = Select-LocalPath $FileMode
            if (-not $raw) { continue }
        }
        if ([string]::IsNullOrWhiteSpace($raw)) {
            if ($Default) { return $Default }
            return $null
        }
        $raw = $raw.Trim()
        if ($raw.Length -ge 2 -and $raw[0] -eq '"' -and $raw[$raw.Length - 1] -eq '"') {
            $raw = $raw.Substring(1, $raw.Length - 2)
        }
        if ($raw -match '^[A-Za-z]:[\\/]|^\\\\' -and $raw -notmatch '["\x00-\x1F]') {
            try { return [IO.Path]::GetFullPath($raw) } catch { }
        }
        Write-Host 'Use a full Windows path, or Enter to cancel / Укажите полный путь или Enter для отмены.'
    }
}

function Invoke-Doctor([string]$GameRoot) {
    $arguments = @('doctor', '--json')
    if ($GameRoot) { $arguments += @('--game-root', $GameRoot) }
    # Decode the Rust diagnostic as UTF-8, including non-Latin Windows paths.
    $previousEncoding = [Console]::OutputEncoding
    try {
        [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        $text = (& $launcher @arguments | Out-String)
        $code = $LASTEXITCODE
    } finally { [Console]::OutputEncoding = $previousEncoding }
    if ($text) { Write-Host $text }
    try { $diagnostic = $text | ConvertFrom-Json } catch { return $null }
    if ($code -ne 0 -or $diagnostic.status -ne 'source_compatible' -or
        $diagnostic.supported_profile -ne $expectedProfile) { return $null }
    $matches = @($diagnostic.candidates | Where-Object { $_.matches_supported_source -eq $true })
    if ($matches.Count -ne 1) { return $null }
    return [string]$matches[0].installation.path
}

try {
    Confirm-Binary $launcher $launcherHash
    Confirm-Binary $client $clientHash
    Write-Host 'LETHAL RUST | Windows x64 review alpha'
    Write-Host 'Requires independently authorised, already-exported local game data.'
    Write-Host 'Требуются разрешённые локальные данные, которые уже экспортированы. Автоизвлечения нет.'
    Write-Host 'Menu startup tested. Complete gameplay, Steam co-op and DLL mod compatibility are not certified.'
    Write-Host 'Проверен запуск меню. Полный цикл, Steam-кооп и DLL-моды пока не подтверждены.'

    # Ordinary Steam discovery is read-only. Rejected/mismatched profiles must not be bypassed.
    $game = Invoke-Doctor ''
    while ([string]::IsNullOrWhiteSpace($game)) {
        Write-Host 'Compatible source not automatically found. Select your authorised local installation only.'
        Write-Host 'Совместимый источник не найден. Укажите свою разрешённую локальную установку.'
        $manual = Read-AbsolutePath 'Game folder / Папка игры (Enter = cancel)'
        if (-not $manual) { exit 2 }
        $game = Invoke-Doctor $manual
    }

    $defaultCache = if ($env:LOCALAPPDATA) {
        Join-Path $env:LOCALAPPDATA 'LethalRust\PrivateCache'
    } else { '' }
    Write-Host ('Default private cache / Приватный кэш по умолчанию: ' + $defaultCache)
    $cache = $null
    if ($defaultCache) {
        $defaultData = Join-Path $defaultCache $expectedProfile
        if ((Test-Path -LiteralPath (Join-Path $defaultData 'prepared.json') -PathType Leaf) -and
            (Test-Path -LiteralPath (Join-Path $defaultData 'runtime-manifest.json') -PathType Leaf)) {
            $cache = $defaultCache
            Write-Host 'Prepared default cache found; checking it automatically / Найден готовый кэш, проверяю автоматически.'
        }
    }
    if (-not $cache) {
        $cache = Read-AbsolutePath 'Private cache root / Путь к приватному кэшу (Enter = default)' $defaultCache
    }
    if (-not $cache) { exit 2 }
    $data = Join-Path $cache $expectedProfile
    $hasReceipt = Test-Path -LiteralPath (Join-Path $data 'prepared.json') -PathType Leaf
    $hasManifest = Test-Path -LiteralPath (Join-Path $data 'runtime-manifest.json') -PathType Leaf
    if (-not ($hasReceipt -and $hasManifest)) {
        Write-Host 'No prepared cache. Supply an existing authorised export; this tool does not extract game content.'
        Write-Host 'Готового кэша нет. Укажите существующий разрешённый экспорт; лаунчер не извлекает ресурсы.'
        $export = Read-AbsolutePath 'Existing private export folder / Папка существующего экспорта (Enter = cancel)'
        if (-not $export) { exit 2 }
        $candidate = Join-Path $export 'lre-local-export.json'
        $defaultManifest = if (Test-Path -LiteralPath $candidate -PathType Leaf) { $candidate } else { '' }
        if ($defaultManifest) { Write-Host ('Manifest / Манифест: ' + $defaultManifest) }
        $manifest = Read-AbsolutePath 'Export manifest path / Путь к манифесту (Enter = default or cancel)' $defaultManifest $true
        if (-not $manifest) { exit 2 }
        Write-Host 'Only your authorised local data may be imported. Stock music/voice and EXE/DLL files are not admitted.'
        Write-Host 'Импортируйте только разрешённые локальные данные. Музыка/голоса оригинала и EXE/DLL не принимаются.'
        $consent = Read-Host 'Type YES to confirm private import / Введите ДА для подтверждения'
        if ($consent -notin @('YES','ДА')) { exit 2 }
        $prepareArgs = @('prepare','--game-root',$game,'--export-root',$export,'--manifest',$manifest,'--cache-root',$cache,'--confirm-local')
        & $launcher @prepareArgs
        if ($LASTEXITCODE -ne 0) { throw 'Private import rejected or incomplete / Импорт отклонён или не завершён.' }
    } else {
        Write-Host 'Existing private cache will be validated; no reimport / Существующий кэш будет перепроверен без повторного импорта.'
    }

    $playArgs = @('play','--game-root',$game,'--cache-root',$cache,'--client',$client,'--client-sha256',$clientHash)
    do {
        $lang = Read-Host 'Language / Язык: [Enter]=keep, RU, EN'
        $lang = $lang.Trim().ToLowerInvariant()
    } while ($lang -notin @('','ru','en'))
    if ($lang) { $playArgs += @('--lang',$lang) }

    do {
        $preset = Read-Host 'Graphics / Графика: [Enter]=keep, Low, Medium, Ultra'
        $preset = $preset.Trim().ToLowerInvariant()
    } while ($preset -notin @('','low','medium','ultra'))
    if ($preset) {
        $change = Read-Host ('Apply selected preset to private settings? YES / Применить выбранный пресет к локальным настройкам? ДА')
        if ($change -in @('YES','ДА')) { $playArgs += @('--preset',$preset) }
        else { Write-Host 'Keeping current graphics / Текущая графика сохранена.' }
    }

    # The launcher separately validates the actual cache and client hash again.
    & $launcher @playArgs
    $exitCode = $LASTEXITCODE
    if ($exitCode -ne 0) { Write-Host 'Client not launched or closed with error / Запуск отклонён или клиент завершился с ошибкой.' }
    exit $exitCode
}
catch {
    Write-Host $_.Exception.Message
    Write-Host 'See README.md for manual verified commands. No security bypass is needed.'
    Write-Host 'Ручные проверяемые команды есть в README.md. Не отключайте системные средства защиты.'
    exit 2
}
