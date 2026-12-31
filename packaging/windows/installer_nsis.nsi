; ==============================================================================
; Nexus Net — Windows NSIS Installer Script
; ==============================================================================
!define PRODUCT_NAME "Nexus Net"
!define PRODUCT_VERSION "0.1.0"
!define PRODUCT_PUBLISHER "Nexus Net Team"
!define PRODUCT_WEB_SITE "https://nexusnet.app"
!define PRODUCT_EXE "nexus-net.exe"

SetCompressor /SOLID lzma
RequestExecutionLevel admin

!include "MUI2.nsh"

!define MUI_ABORTWARNING
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"

; Installer Pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

; Uninstaller Pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Name "${PRODUCT_NAME} ${PRODUCT_VERSION}"
OutFile "..\dist\windows\NexusNet_Setup_v${PRODUCT_VERSION}.exe"
InstallDir "$PROGRAMFILES64\Nexus Net"
InstallDirRegKey HKLM "Software\NexusNet" "InstallDir"

Section "MainSection" SEC01
    SetOutPath "$INSTDIR"
    SetOverwrite ifnewer
    
    File "..\target\release\nexus-net.exe"
    
    ; Create Desktop & Start Menu Shortcuts
    CreateDirectory "$SMPROGRAMS\Nexus Net"
    CreateShortcut "$SMPROGRAMS\Nexus Net\Nexus Net.lnk" "$INSTDIR\nexus-net.exe"
    CreateShortcut "$SMPROGRAMS\Nexus Net\Uninstall Nexus Net.lnk" "$INSTDIR\uninstall.exe"
    CreateShortcut "$DESKTOP\Nexus Net.lnk" "$INSTDIR\nexus-net.exe"
    
    ; Write registry entries for Add/Remove Programs
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\NexusNet" "DisplayName" "${PRODUCT_NAME}"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\NexusNet" "UninstallString" "$INSTDIR\uninstall.exe"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\NexusNet" "DisplayIcon" "$INSTDIR\nexus-net.exe"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\NexusNet" "DisplayVersion" "${PRODUCT_VERSION}"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\NexusNet" "Publisher" "${PRODUCT_PUBLISHER}"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\NexusNet" "URLInfoAbout" "${PRODUCT_WEB_SITE}"
    
    WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
    Delete "$DESKTOP\Nexus Net.lnk"
    Delete "$SMPROGRAMS\Nexus Net\Nexus Net.lnk"
    Delete "$SMPROGRAMS\Nexus Net\Uninstall Nexus Net.lnk"
    RMDir "$SMPROGRAMS\Nexus Net"
    
    Delete "$INSTDIR\nexus-net.exe"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    
    DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\NexusNet"
    DeleteRegKey HKLM "Software\NexusNet"
SectionEnd
