@echo off
chcp 65001 >nul
title Desinstalar o Pluma
cd /d "%TEMP%"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Instalar-Pluma.ps1" -Desinstalar
