; 0.2.0까지 설치하던 python.exe 호환 읽기 폴더를 지운다(덮어쓰기 설치에서는 남는다)
!macro NSIS_HOOK_PREINSTALL
  RMDir /r "$INSTDIR\python"
!macroend
