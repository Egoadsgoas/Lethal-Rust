[CmdletBinding()]param()
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$m=Get-Content -LiteralPath (Join-Path $root 'SOURCE-MANIFEST.json') -Raw|ConvertFrom-Json
foreach($row in $m.files){$p=Join-Path $root ($row.path.Replace('/','\'));$real=(Resolve-Path -LiteralPath $p).Path;if(!$real.StartsWith($root+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'manifest path escaped root'};if((Get-FileHash -LiteralPath $real).Hash.ToLowerInvariant() -ne $row.sha256){throw ('changed source: '+$row.path)}}
Write-Output 'Source snapshot hashes verified. No executable build or game test was performed.'
