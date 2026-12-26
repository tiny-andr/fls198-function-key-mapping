@echo off
rem Deprecated shim: the build now runs on PowerShell 7 (build.ps1).
setlocal
pwsh -NoProfile -ExecutionPolicy Bypass -File "%~dp0build.ps1" %*
exit /b %errorlevel%
