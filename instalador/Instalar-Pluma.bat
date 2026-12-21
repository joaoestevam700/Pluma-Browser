@echo off
chcp 65001 >nul
title Instalar o Pluma
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Instalar-Pluma.ps1"
