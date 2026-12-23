# Lista ou aciona as sessões de mídia do Windows (as mesmas das teclas de mídia).
# Uso: midia.ps1 listar | midia.ps1 pausar|tocar|proxima <parte do nome do app>
param([string]$Acao = "listar", [string]$App = "")
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
[void][Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
[void][Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties, Windows.Media.Control, ContentType = WindowsRuntime]
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq "AsTask" -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Wait-Op($op, $type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); if (-not $t.Wait(5000)) { throw "sem resposta" }; $t.Result }
$m = Wait-Op ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
foreach ($s in $m.GetSessions()) {
  if ($Acao -eq "listar") {
    $p = Wait-Op ($s.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties])
    [pscustomobject]@{ app = $s.SourceAppUserModelId; estado = "$($s.GetPlaybackInfo().PlaybackStatus)"; titulo = $p.Title; artista = $p.Artist; capa = [bool]$p.Thumbnail; fim = [int]$s.GetTimelineProperties().EndTime.TotalSeconds } | ConvertTo-Json -Compress
  } elseif ($s.SourceAppUserModelId -like "*$App*") {
    $op = switch ($Acao) { "pausar" { $s.TryPauseAsync() } "tocar" { $s.TryPlayAsync() } "proxima" { $s.TrySkipNextAsync() } }
    Wait-Op $op ([bool])
  }
}
