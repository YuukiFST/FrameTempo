@echo off
rem Uso: build.cmd <pasta de saida>
call "%ProgramFiles(x86)%\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul 2>nul
cl /nologo /utf-8 /std:c++17 /O2 /EHsc /W4 /WX /MT /DUNICODE "%~dp0FrameTempoBench.cpp" /Fo"%TEMP%\\" /Fe"%~1\FrameTempoBench.exe" /link /SUBSYSTEM:WINDOWS /MANIFEST:EMBED /MANIFESTUAC:"level='requireAdministrator' uiAccess='false'"
