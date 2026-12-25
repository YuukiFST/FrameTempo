@echo off
rem Usage: build.cmd <output folder>
call "%ProgramFiles(x86)%\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul 2>nul
rc /nologo /fo "%TEMP%\FrameTempoBench.res" "%~dp0FrameTempoBench.rc" || exit /b 1
cl /nologo /utf-8 /std:c++17 /O2 /EHsc /W4 /WX /MT /DUNICODE "%~dp0FrameTempoBench.cpp" "%TEMP%\FrameTempoBench.res" /Fo"%TEMP%\\" /Fe"%~1\FrameTempoBench.exe" /link /SUBSYSTEM:WINDOWS /MANIFEST:EMBED /MANIFESTUAC:"level='requireAdministrator' uiAccess='false'"
