!include "${__FILEDIR__}\..\..\..\..\deploy\windows\mise-a-jour-par-defaut.nsh"

; Riftcom remplace OpenVox Server : l'ancienne version est fermée puis désinstallée avant l'installation.
; Rien n'est perdu : les réglages, l'identité et les clés (dans %APPDATA%\OpenVox Server) sont conservés et repris par Riftcom au premier lancement.
!macro NSIS_HOOK_PREINSTALL
  nsExec::Exec 'taskkill /F /IM openvox-server-desktop.exe'
  Pop $0
  ; L'ancienne version a laissé son désinstalleur dans le registre (utilisateur courant, ou machine).
  StrCpy $R0 ""
  ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenVox Server" "QuietUninstallString"
  ${If} $R0 == ""
    ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenVox Server" "UninstallString"
    ${If} $R1 != ""
      StrCpy $R0 '$R1 /S'
    ${EndIf}
  ${EndIf}
  ${If} $R0 == ""
    ReadRegStr $R0 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenVox Server" "QuietUninstallString"
  ${EndIf}
  ${If} $R0 != ""
    ExecWait '$R0' $0
    Sleep 2000
  ${EndIf}
  ; Ancien démarrage avec Windows (la nouvelle valeur est écrite par Riftcom Server au premier lancement).
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "OpenVoxServer"
!macroend

; Fin d'installation : proposer d'ouvrir le guide et le journal des changements, installés à côté du programme (français, anglais, espagnol, italien, allemand).
; Langue de l'installeur : français (1036), espagnol (1034), italien (1040), allemand (1031) -> pages dans cette langue, sinon anglais. Autres langues : ajouter un cas ici et dans docs/.
; Pas de question lors d'une installation silencieuse (/S) ni d'une mise à jour automatique.
!macro NSIS_HOOK_POSTINSTALL
  ; Reste d'un installeur antérieur à la 0.30.0, qui mettait l'épingle de côté.
  Delete "$TEMP\riftcomsrv_pin.lnk"
  ; Windows garde les icônes en mémoire : s'il a cherché la nôtre pendant que le programme était désinstallé, il afficherait
  ; une page blanche dans la barre des tâches. SHCNE_ASSOCCHANGED + SHCNF_FLUSH : il relit les icônes tout de suite.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
  IfSilent riftcom_docs_done
  StrCmp $PassiveMode 1 riftcom_docs_done ; mise à jour en un clic : l'application redémarre sans rien demander
  ${If} $LANGUAGE == 1036
    MessageBox MB_YESNO|MB_ICONQUESTION "Installation terminée.$\r$\n$\r$\nOuvrir le guide (LISEZMOI) et le journal des changements ?" IDNO riftcom_docs_done
    ExecShell "open" "$INSTDIR\LISEZMOI.html"
    ExecShell "open" "$INSTDIR\CHANGELOG.html"
  ${ElseIf} $LANGUAGE == 1034
    MessageBox MB_YESNO|MB_ICONQUESTION "Instalación terminada.$\r$\n$\r$\n¿Abrir la guía (README) y el historial de cambios?" IDNO riftcom_docs_done
    ExecShell "open" "$INSTDIR\README.es.html"
    ExecShell "open" "$INSTDIR\CHANGELOG.es.html"
  ${ElseIf} $LANGUAGE == 1040
    MessageBox MB_YESNO|MB_ICONQUESTION "Installazione completata.$\r$\n$\r$\nAprire la guida (README) e il registro delle modifiche?" IDNO riftcom_docs_done
    ExecShell "open" "$INSTDIR\README.it.html"
    ExecShell "open" "$INSTDIR\CHANGELOG.it.html"
  ${ElseIf} $LANGUAGE == 1031
    MessageBox MB_YESNO|MB_ICONQUESTION "Installation abgeschlossen.$\r$\n$\r$\nAnleitung (README) und Änderungsprotokoll öffnen?" IDNO riftcom_docs_done
    ExecShell "open" "$INSTDIR\README.de.html"
    ExecShell "open" "$INSTDIR\CHANGELOG.de.html"
  ${Else}
    MessageBox MB_YESNO|MB_ICONQUESTION "Installation complete.$\r$\n$\r$\nOpen the guide (README) and the changelog?" IDNO riftcom_docs_done
    ExecShell "open" "$INSTDIR\README.en.html"
    ExecShell "open" "$INSTDIR\CHANGELOG.en.html"
  ${EndIf}
  riftcom_docs_done:
!macroend

; À la désinstallation : retirer le démarrage avec Windows. Les données (clé du serveur, salons, rôles, utilisateurs,
; dans %APPDATA%\Riftcom Server) ne sont JAMAIS supprimées : elles contiennent l'identité du serveur.
!macro NSIS_HOOK_POSTUNINSTALL
  ; Vraie désinstallation (pas une mise à jour) : l'épingle de la barre des tâches vient d'être retirée par le désinstalleur.
  ; Ne pas laisser son raccourci derrière elle ; un installeur ne peut pas réépingler, c'est à l'utilisateur de le faire.
  ${If} $UpdateMode <> 1
    ReadEnvStr $R8 APPDATA
    Delete "$R8\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\Riftcom Server.lnk"
  ${EndIf}
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "RiftcomServer"
!macroend
