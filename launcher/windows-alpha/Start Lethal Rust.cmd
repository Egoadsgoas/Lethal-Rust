@echo off
setlocal DisableDelayedExpansion
pushd "%~dp0" || exit /b 2
powershell.exe -NoLogo -NoProfile -STA -File ".\Start-Lethal-Rust.ps1"
set "LRE_EXIT=%ERRORLEVEL%"
popd
if not "%LRE_EXIT%"=="0" (
  echo.
  echo Launch did not complete successfully. Read README.md and the message above.
  echo If Windows blocks the script, use the manual launcher commands in README.md.
  echo Do not disable your execution policy or security controls.
  pause
)
exit /b %LRE_EXIT%
