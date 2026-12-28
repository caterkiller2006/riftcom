; Commun aux deux installeurs (client et serveur), inclus par leurs `hooks.nsh`.
;
; Quand une version plus ancienne est déjà là, Tauri propose par défaut de la désinstaller d'abord : l'épingle de la barre des
; tâches est alors perdue, pour rien. Ici, « installer par-dessus » est présélectionné et conseillé ; désinstaller reste possible.
; Seule la mise à jour est concernée : même version ou retour en arrière gardent le choix d'origine.
;
; On s'appuie sur `$ReinstallPageCheck` (2 : deuxième choix coché) du modèle de Tauri plutôt que de recopier ce modèle entier,
; qui change d'une version à l'autre de l'outil. Les textes correspondants sont dans `langues-installeur/` : ce sont ceux de
; tauri-cli 2.13.1, sauf `olderOrUnknownVersionInstalled` et `dontUninstall` (et des fautes corrigées en français).

!define MUI_CUSTOMFUNCTION_GUIINIT RiftcomGuiInit

; Défini par le modèle après la page de réinstallation : ses variables existent donc déjà.
!macro NSIS_HOOK_PREFINISHPAGE
  Function RiftcomGuiInit
    ReadRegStr $0 SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${If} $0 != ""
      nsis_tauri_utils::SemverCompare "${VERSION}" $0
      Pop $0
      ${If} $0 = 1
        StrCpy $ReinstallPageCheck 2
      ${EndIf}
    ${EndIf}
  FunctionEnd
!macroend
