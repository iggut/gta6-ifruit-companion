@echo off
setlocal
set "VODKA_CONSOLE=series-x"
if /I "%VODKA_PROFILE%"=="s" set "VODKA_CONSOLE=series-s"
if "%VODKA_IFRUIT%"=="0" goto stock
set "LARP_IFRUIT=1"
"%~dp0vodka-ifruit.exe" run "%~1" --execute --console %VODKA_CONSOLE%
exit /b %ERRORLEVEL%

:stock
set "LARP_IFRUIT="
"%~dp0vodka.exe" run "%~1" --execute --console %VODKA_CONSOLE%
exit /b %ERRORLEVEL%
