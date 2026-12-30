@echo off
setlocal
rem Save next to the EXE as <exe basename>.diagnostic.cmd.
set "MXB_LAUNCH_NAME=%~dpn0"
powershell.exe -Command "$ErrorActionPreference='Stop'; try { $exe = Get-Item -LiteralPath ([IO.Path]::ChangeExtension($env:MXB_LAUNCH_NAME, 'exe')); $log = Join-Path $exe.DirectoryName ('startup-' + $PID + '.log'); Write-Host $log; $app = Start-Process -FilePath $exe.FullName -WorkingDirectory $exe.DirectoryName -WindowStyle Normal -PassThru -RedirectStandardError $log; $null = $app.Handle; if ($app.WaitForExit(3500) -and $app.ExitCode -ne 0) { Get-Content -LiteralPath $log -Encoding UTF8 -Tail 8; exit 1 }; exit 0 } catch { Write-Host $_; exit 1 }"
if errorlevel 1 (
  pause
  exit /b 1
)
endlocal
