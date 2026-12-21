; 덮어쓰기 설치 전에 이전 python 폴더(0.2.0까지의 DRM 호환 읽기, 0.2.6부터의 pypdf 호환 열기)를 지우고 새로 넣는다
!macro NSIS_HOOK_PREINSTALL
  RMDir /r "$INSTDIR\python"
!macroend
