@echo off
setlocal
set "VODKA_CONSOLE=series-x"
if /I "%VODKA_PROFILE%"=="s" set "VODKA_CONSOLE=series-s"
if "%VODKA_FRUITBOWL%"=="0" goto stock
rem FruitBowl runtime (patched vodka + iFruit Companion bridge); VISE loads via WINEDLLOVERRIDES
"%~dp0vodka-fruitbowl.exe" run "%~1" --execute --console %VODKA_CONSOLE%
exit /b %ERRORLEVEL%

:stock
"%~dp0vodka.exe" run "%~1" --execute --console %VODKA_CONSOLE%
exit /b %ERRORLEVEL%
