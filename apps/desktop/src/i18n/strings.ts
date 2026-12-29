/**
 * Every text the UI shows, in Italian (the default: the classes are Italian) and English.
 * Emoji are not here: they live in `feedback/emoji.ts`.
 */

import { ERROR_CODES, type BibColour, type ErrorCode, type Judgement } from "../ipc/contract";
import type { FunTitle } from "../round/fun-title";
import { MAX_PLAYER_NAME_LENGTH } from "../round/player-name";
import type { GamepadButtonNames, KeyboardKeyNames, PromptLabel } from "../view/prompts";

/** The languages of the UI. */
export const LANGUAGES = ["it", "en"] as const;

/** A language of the UI. */
export type Language = (typeof LANGUAGES)[number];

/** The language when nothing else is known. */
export const DEFAULT_LANGUAGE: Language = "it";

/** Problems the UI finds by itself, before asking the engine. */
export const LOCAL_ERROR_CODES = ["emptyUrl", "trimText", "nameTooLong"] as const;

/** What went wrong, as the UI explains it: an engine error code or a local one. */
export type UiErrorCode = ErrorCode | (typeof LOCAL_ERROR_CODES)[number];

/** Every error code the UI must explain. */
export const UI_ERROR_CODES: readonly UiErrorCode[] = [...ERROR_CODES, ...LOCAL_ERROR_CODES];

/** The texts of one language. */
export interface Strings {
  readonly language: Language;
  /** The locale numbers are formatted in. */
  readonly locale: string;
  readonly appName: string;
  readonly otherLanguage: string;
  /** What assistive technologies call the prompt bar. */
  readonly promptBarLabel: string;
  /** What each prompt of the prompt bar says it does (ADR 0025). */
  readonly prompts: Readonly<Record<PromptLabel, string>>;
  /** The keyboard keys whose names differ between languages, for the prompt bar's keycaps. */
  readonly keyNames: KeyboardKeyNames;
  /** A gamepad's face buttons named by position, for assistive technologies (ADR 0026). */
  readonly padButtons: GamepadButtonNames;
  readonly gameMenuTitle: string;
  readonly gameMenuResume: string;
  /** The game menu's full-screen row: "Schermo intero ◀ Sì ▶". */
  readonly fullscreenSetting: string;
  readonly quitGame: string;
  /** The game menu's "Libera spazio": empties the playback cache (ADR 0028), with the size. */
  readonly freeSpace: (size: string | null) => string;
  readonly freeSpaceQuestion: (size: string) => string;
  readonly freeSpaceYes: string;
  readonly freeSpaceNo: string;
  readonly freeSpaceWorking: string;
  readonly freeSpaceDone: (size: string) => string;
  readonly freeSpaceNothing: string;
  readonly freeSpaceFailed: string;
  /** The app version at the foot of the game menu, for bug reports: "Versione 0.1.0". */
  readonly appVersion: (version: string) => string;

  readonly urlLabel: string;
  readonly urlPlaceholder: string;
  readonly prepare: string;

  readonly libraryTitle: string;
  readonly libraryLoading: string;
  readonly libraryEmpty: string;
  readonly librarySearch: string;
  readonly libraryNoMatch: string;
  readonly libraryDuration: (duration: string) => string;
  readonly libraryPeople: (count: number, rank: number) => string;
  readonly libraryMirror: (mirrored: boolean) => string;
  readonly libraryParts: (count: number) => string;
  readonly libraryPreparedOn: (date: string) => string;
  /** When a video was last danced, in the library's facts: today, yesterday, days ago, on a date. */
  readonly libraryDancedToday: string;
  readonly libraryDancedYesterday: string;
  readonly libraryDancedDaysAgo: (days: number) => string;
  readonly libraryDancedOn: (date: string) => string;
  readonly libraryDance: string;
  /** The mark of a tile whose video is in the playback cache, and what it means (ADR 0028). */
  readonly libraryReady: string;
  readonly libraryReadyHint: string;
  readonly libraryDelete: string;
  readonly libraryConfirmDelete: (title: string) => string;
  readonly libraryConfirmYes: string;
  readonly libraryConfirmNo: string;
  readonly libraryDeleting: string;
  readonly libraryCopyLink: string;
  readonly libraryLinkCopied: string;
  readonly libraryCopyLinkByHand: string;
  readonly libraryReanalyse: string;
  /**
   * The question before analysing a library entry again; `cached` says whether its video is in
   * the playback cache, so that it is not downloaded again (ADR 0028).
   */
  readonly libraryConfirmReanalyse: (title: string, duration: string, cached: boolean) => string;
  readonly libraryConfirmReanalyseYes: string;
  readonly libraryConfirmReanalyseNo: string;
  /** The options menu of a library tile (ADR 0024): its "⋯" button and its key. */
  readonly libraryOptions: string;
  readonly libraryOptionsClose: string;
  /** The page of the library grid on show, from 1. */
  readonly libraryPage: (page: number, pages: number) => string;
  readonly libraryPreviousPage: string;
  readonly libraryNextPage: string;
  /**
   * The library's tabs (ADR 0033), when this computer has the shared data: the teacher's own
   * dances, and the community library.
   */
  readonly libraryTabMine: string;
  readonly libraryTabCommunity: string;
  /** The community library's states: loading, unreachable (with "Riprova"), key refused, empty. */
  readonly communityLoading: string;
  readonly communityUnreachable: string;
  readonly communityRetry: string;
  readonly communityKeyRefused: string;
  readonly communityEmpty: string;
  /** The mark of a community dance already in the teacher's own library. */
  readonly communityMine: string;
  /** The facts band of a community dance: when it was first shared, how many times downloaded. */
  readonly communitySharedOn: (date: string) => string;
  readonly communityDownloads: (count: number) => string;
  /** The keys of the library grid, shown under it. */

  readonly preparingTitle: string;
  readonly reanalysingTitle: string;
  readonly preparationStarting: string;
  readonly downloading: string;
  readonly downloadedOf: (downloaded: string, total: string) => string;
  readonly preparingPoseModels: string;
  readonly preparingPoseModelsDetail: string;
  /** The loading screen while the colleagues' server is asked for the moves (ADR 0033). */
  readonly lookingUpSharedAnalysis: string;
  /** The loading screen while a colleague's moves download. */
  readonly downloadingSharedAnalysis: string;
  readonly extracting: string;
  readonly extractedOf: (reached: string, duration: string) => string;
  readonly cancel: string;
  readonly cancelling: string;
  /** The in-app question before cancelling a preparation, with the safe answer first. */
  readonly cancelPreparationQuestion: string;
  readonly cancelPreparationWarning: string;
  readonly cancelPreparationNo: string;
  readonly cancelPreparationYes: string;
  /** The loading screen (ADR 0030): a library dance's title, the time left, the hint under the bar. */
  readonly loadingLibraryTitle: string;
  /** The loading screen's title for a dance of the community library. */
  readonly loadingCommunityTitle: string;
  readonly videoFetched: string;
  readonly timeLeftEstimating: string;
  readonly timeLeftAlmost: string;
  readonly timeLeftUnderMinute: string;
  readonly timeLeftMinutes: (minutes: number) => string;
  readonly timeLeftOverHour: string;
  readonly loadingLeaveOpen: string;
  readonly loadingLibraryHint: string;

  readonly readyTitle: string;
  readonly videoLength: (duration: string) => string;
  readonly fromStore: string;
  /** The lobby's note for moves downloaded from the colleagues' server (ADR 0033). */
  readonly fromColleagues: string;
  readonly carriedOverAll: string;
  readonly carriedOverReferenceLost: string;
  readonly carriedOverJoinsDropped: (count: number) => string;
  /** How many players' dancers were not found again after a re-analysis. */
  readonly carriedOverPlayerDancersDropped: (count: number) => string;
  readonly danceSegments: (segments: string) => string;
  readonly noDanceSegments: string;
  /**
   * On the ready screen, when the dance trim and the dancers chosen leave some players' dancers
   * without any dancing: those players would rest for the whole round.
   */
  readonly restingPlayersWarning: (names: readonly string[]) => string;
  /** The same warning in one short line, for the lobby. */
  readonly restingPlayersShort: (names: readonly string[]) => string;
  readonly candidatesLegend: string;
  readonly candidatesHint: string;
  readonly candidate: (number: number) => string;
  readonly proposedCandidate: string;
  readonly candidateScreenTime: (duration: string) => string;
  readonly selectingCandidate: string;
  readonly showEveryoneCandidates: (count: number) => string;
  readonly showFewerCandidates: string;
  readonly briefCandidatesHint: string;
  /** The pages of the candidate cards, when they do not fit one row. */
  readonly previousCandidates: string;
  readonly nextCandidates: string;
  readonly candidatesPage: (page: number, pages: number) => string;
  readonly samePerson: string;
  readonly samePersonHint: string;
  readonly joinHint: string;
  readonly joinCandidates: (count: number) => string;
  readonly cancelJoin: string;
  readonly joinedCandidate: (parts: number) => string;
  readonly autoJoinedCandidate: (parts: number) => string;
  /** The badge of a joined candidate on its card, which separates it: "🔗 3 ✕". */
  readonly joinedBadge: (parts: number) => string;
  readonly separateCandidate: string;
  readonly separateCandidateHint: string;
  readonly regroupingCandidates: string;
  readonly trimLegend: string;
  readonly trimStart: string;
  readonly trimEnd: string;
  /** What an empty start or end of the dance trim means. */
  readonly trimStartPlaceholder: string;
  readonly trimEndPlaceholder: string;
  /** How the start and end of the dance trim are set, with the keys or by typing. */
  readonly trimHint: string;
  readonly cameraLabel: string;
  readonly camerasLoading: string;
  readonly noCamera: string;
  readonly reloadCameras: string;
  /** What the webcam setting is for. */
  readonly cameraHint: string;
  readonly mirrorLegend: string;
  readonly mirrorOn: string;
  readonly mirrorOff: string;
  readonly mirrorOnHint: string;
  readonly mirrorOffHint: string;
  readonly playerCount: (count: number) => string;
  readonly playersHint: string;
  readonly identificationLegend: string;
  readonly byZone: string;
  readonly byBib: string;
  readonly bibsHint: string;
  readonly bibColours: Readonly<Record<BibColour, string>>;
  readonly playerNamesLegend: string;
  readonly playerNamesHint: string;
  readonly playerNameLabel: (number: number) => string;
  readonly bibLabel: (number: number) => string;
  /** The switch that gives each player their own dancer to follow. */
  readonly ownDancers: string;
  readonly ownDancersHint: string;
  /** The label of the choice of the dancer the player follows. */
  readonly dancerLabel: (number: number) => string;
  /** The values of a setting that is on or off, such as each player following their own dancer. */
  readonly yes: string;
  readonly no: string;
  /** The lobby's player cards: adding a player, removing the last one. */
  readonly addPlayer: string;
  readonly addPlayerLabel: (number: number) => string;
  readonly removePlayer: string;
  readonly removePlayerLabel: (number: number) => string;
  /** What the bib colour of a player's card does. */
  readonly bibHint: string;
  /** What the dancer of a player's card does. */
  readonly dancerHint: string;
  /** The back button of the lobby and of the settings screen. */
  readonly back: string;
  /** The question before leaving the lobby for the library, with the safe answer first. */
  readonly leaveLobbyQuestion: string;
  /** What leaving keeps: the video stays ready in the library (ADR 0028). */
  readonly leaveLobbyWarning: string;
  readonly leaveLobbyNo: string;
  readonly leaveLobbyYes: string;
  /** The dance settings: the lobby's entry, the line that sums them up, and their tabs. */
  readonly danceSettings: string;
  readonly danceSettingsHint: string;
  /** On the lobby's settings entry: the tabs that need the teacher's eye. */
  readonly settingsToCheck: (tabs: readonly string[]) => string;
  readonly settingsTabs: Readonly<Record<DanceSettingsTabName, string>>;
  readonly followsSummary: (dancer: string) => string;
  readonly zonesSummary: string;
  readonly bibsSummary: string;
  readonly wholeVideo: string;
  readonly trimSummary: (start: string, end: string) => string;
  readonly start: string;
  readonly startingRound: string;
  readonly roundStopped: string;
  readonly newVideo: string;

  readonly go: string;
  readonly roundPaused: string;
  readonly playbackProgress: string;
  readonly playbackPosition: (elapsed: string, duration: string) => string;
  /** The pause menu: resume (after a countdown), restart, or quit to the ready screen. */
  readonly resume: string;
  readonly restart: string;
  readonly quit: string;
  readonly quitQuestion: string;
  /** Why quitting is asked first: the round's scores are lost. */
  readonly quitWarning: string;
  readonly quitYes: string;
  readonly quitNo: string;
  /** Over the resume countdown. */
  readonly resuming: string;
  readonly restarting: string;
  readonly tapToPlay: string;
  readonly cameraStalled: string;
  readonly cameraFailedHint: string;
  /** In the lane of a player the camera does not see, after the waiting emoji. */
  readonly waitingForPlayer: string;
  /** The developer overlay: the capture-to-pose latency, in milliseconds. */
  readonly developerLatency: (latestMs: number, meanMs: number, worstMs: number) => string;
  readonly developerNoLatency: string;

  readonly resultsTitle: string;
  readonly player: (number: number) => string;
  readonly place: (place: number) => string;
  readonly points: string;
  readonly bestStreak: string;
  /** On the results card of a player the camera never saw. */
  readonly didNotPlay: string;
  /** On the results card of a player whose dancer did not dance in the round: they rested. */
  readonly restedThroughout: string;
  /** How many of the round's moves the camera saw the player in, when it missed some. */
  readonly seenMoves: (seen: number, total: number) => string;
  readonly playAgain: string;
  readonly changePlayers: string;
  /** The winner of a round of several players. */
  readonly winner: (name: string) => string;
  /** The players who share the win. */
  readonly tie: (names: readonly string[]) => string;
  /** Said with the results when the players followed different dancers. */
  readonly differentParts: string;
  /** The dancer a player followed, by the ready screen's numbering. */
  readonly followedDancer: (dancer: string) => string;
  /** Over the last frame of a finished round, before the results (ADR 0023). */
  readonly roundFinished: string;
  /** Moves the results sequence on to its next step. */
  readonly resultsNext: string;
  /** Skips the rest of the results sequence, to the menu. */
  readonly resultsSkip: string;
  /** On the results menu: back to the library, to dance another video. */
  readonly otherDance: string;
  /** The replay of each player's best move on the results. */
  readonly replay: ReplayStrings;
  /** The app's own updates: the game menu's check, the update dialog and its progress (ADR 0031). */
  readonly updates: UpdateStrings;
  /** The colleagues' server: the game menu's entry and its dialog (ADR 0033). */
  readonly colleagues: ColleaguesStrings;
  readonly levels: Readonly<Record<Judgement, string>>;
  readonly funTitles: Readonly<Record<FunTitle, string>>;

  readonly errors: Readonly<Record<UiErrorCode, string>>;
}

/** The tabs of the dance settings screen (`view/ready-summary.ts`). */
export type DanceSettingsTabName = "follow" | "mirror" | "players" | "webcam" | "trim";

/** The texts of the replay of each player's best move on the results. */
export interface ReplayStrings {
  /** What the replay is, for screen readers. */
  readonly title: string;
  /** The caption of a player who has a name. */
  readonly named: (name: string) => string;
  /** The caption of a player without a name, by number, among several players. */
  readonly numbered: (number: number) => string;
  /** The caption of the only player of the round, without a name. */
  readonly solo: string;
  /** Under the dancer's skeleton. */
  readonly dancer: string;
  /** Under the skeleton of the only player of the round, without a name. */
  readonly you: string;
  /** The button that hides the replay. */
  readonly skip: string;
}

/** The texts of the colleagues' server's dialog (ADR 0033). */
export interface ColleaguesStrings {
  /** The game menu's entry, and the dialog's title. */
  readonly title: string;
  /** What the server is for, without one. */
  readonly intro: string;
  /** The invitation field's label and its placeholder. */
  readonly invitationLabel: string;
  readonly invitationPlaceholder: string;
  /** How to connect: paste the invitation. */
  readonly pasteHint: string;
  readonly connect: string;
  readonly connecting: string;
  /** While the dialog reads the server of this computer. */
  readonly reading: string;
  /** The server this computer is connected to, and the label of its key. */
  readonly connected: (host: string, label: string) => string;
  /** How the server fared lately. */
  readonly statusReady: string;
  readonly statusUnreachable: string;
  readonly statusKeyRefused: string;
  /** The sharing switch, and what it shares. */
  readonly sharing: string;
  readonly sharingHint: string;
  readonly disconnect: string;
  /** The question before disconnecting, with the safe answer first. */
  readonly disconnectQuestion: string;
  readonly disconnectNo: string;
  readonly disconnectYes: string;
  /** Once disconnected. */
  readonly disconnected: string;
  /** Why connecting, switching or disconnecting failed. */
  readonly invalidInvitation: string;
  readonly unreachable: string;
  readonly keyRefused: string;
  readonly incompatible: string;
  readonly notSaved: string;
  readonly failed: string;
}

/** The texts of the app's own updates (ADR 0031). */
export interface UpdateStrings {
  /** The game menu's entry. */
  readonly check: string;
  /** The game menu's entry while it checks. */
  readonly checking: string;
  /** The newest version is installed, `version`. */
  readonly upToDate: (version: string | null) => string;
  /** The check found no network. */
  readonly offline: string;
  /** The check failed for another reason. */
  readonly checkFailed: string;
  /** The update dialog's title. */
  readonly offerTitle: (version: string) => string;
  /** The update dialog's question, with the installed version. */
  readonly offerQuestion: (currentVersion: string) => string;
  readonly accept: string;
  readonly later: string;
  readonly skip: string;
  /** The progress screen's title. */
  readonly downloadingTitle: (version: string) => string;
  /** Under the bar while it downloads. */
  readonly downloadingHint: string;
  /** Once downloaded and verified. */
  readonly installing: string;
  readonly cancel: string;
  /** The title of a failed installation. */
  readonly failedTitle: string;
  /** Why it failed: the network, or anything else; the installed version stays. */
  readonly failedNetwork: (currentVersion: string) => string;
  readonly failedOther: (currentVersion: string) => string;
  /** Closes the message of a failed installation. */
  readonly failedClose: string;
}

const italian: Strings = {
  language: "it",
  locale: "it-IT",
  appName: "Ballaconme",
  otherLanguage: "English",
  promptBarLabel: "Tasti",
  prompts: {
    confirm: "Conferma",
    dance: "Balla",
    next: "Avanti",
    type: "Scrivi",
    submit: "Invia",
    done: "Fatto",
    change: "Cambia",
    options: "Opzioni",
    separate: "Separa",
    page: "Pagina",
    tab: "Scheda",
    settings: "Impostazioni",
    back: "Indietro",
    cancel: "Annulla",
    close: "Chiudi",
    no: "No",
    resume: "Riprendi",
    menu: "Menu",
    skip: "Salta",
    library: "Libreria",
    dances: "Balli",
    pause: "Pausa",
  },
  keyNames: { pageUp: "PagSu", pageDown: "PagGiù", space: "Spazio" },
  padButtons: { south: "Pulsante in basso", east: "Pulsante a destra", west: "Pulsante a sinistra" },
  gameMenuTitle: "Menu",
  gameMenuResume: "Continua",
  fullscreenSetting: "Schermo intero",
  quitGame: "Esci dal gioco",
  freeSpace: (size) => (size === null ? "Libera spazio" : `Libera spazio (${size})`),
  freeSpaceQuestion: (size) =>
    `Eliminare i video salvati su questo computer (${size})? I balli preparati restano: ogni video si scarica di nuovo quando lo balli.`,
  freeSpaceYes: "Sì, libera",
  freeSpaceNo: "No, tienili",
  freeSpaceWorking: "Libero spazio…",
  freeSpaceDone: (size) => `Liberati ${size}.`,
  freeSpaceNothing: "Nessun video salvato: lo spazio è già libero.",
  freeSpaceFailed: "Non riesco a liberare lo spazio. Riprova più tardi.",
  appVersion: (version) => `Versione ${version}`,

  urlLabel: "Incolla l'indirizzo del video",
  urlPlaceholder: "https://www.youtube.com/watch?v=…",
  prepare: "Prepara",

  libraryTitle: "Balli già preparati",
  libraryLoading: "Carico i balli già preparati…",
  libraryEmpty:
    "Qui troverai i video che prepari: potrai ballarli di nuovo senza incollare l'indirizzo. Incolla qui sopra l'indirizzo del primo.",
  librarySearch: "Cerca per titolo",
  libraryNoMatch: "Nessun ballo corrisponde alla ricerca.",
  libraryDuration: (duration) => `Durata ${duration}`,
  libraryPeople: (count, rank) =>
    count === 1 ? "1 ballerino" : `Segue il Ballerino ${rank} di ${count}`,
  libraryMirror: (mirrored) => (mirrored ? "Specchio acceso" : "Specchio spento"),
  libraryParts: (count) =>
    count === 0
      ? "Nessuna parte da ballare trovata"
      : count === 1
        ? "1 parte da ballare"
        : `${count} parti da ballare`,
  libraryPreparedOn: (date) => `Preparato il ${date}`,
  libraryDancedToday: "Ballato oggi",
  libraryDancedYesterday: "Ballato ieri",
  libraryDancedDaysAgo: (days) => `Ballato ${days} giorni fa`,
  libraryDancedOn: (date) => `Ballato il ${date}`,
  libraryDance: "Balla",
  libraryReady: "Pronto",
  libraryReadyHint: "pronto, senza download",
  libraryDelete: "Elimina",
  libraryConfirmDelete: (title) =>
    `Eliminare «${title}»? I passi studiati andranno persi: per ballarlo di nuovo andranno studiati da capo.`,
  libraryConfirmYes: "Sì, elimina",
  libraryConfirmNo: "No, tienilo",
  libraryDeleting: "Elimino…",
  libraryCopyLink: "Copia link",
  libraryLinkCopied: "Link copiato",
  libraryCopyLinkByHand: "Copia il link da qui:",
  libraryReanalyse: "Analizza di nuovo",
  libraryConfirmReanalyse: (title, duration, cached) =>
    `Analizzare di nuovo «${title}»? ${cached ? "Il video è già su questo computer:" : "Il video viene scaricato di nuovo e"} lo studio dei passi dura circa quanto il video (${duration}). Le tue scelte (chi seguire, specchio, carte unite) restano dove possibile.`,
  libraryConfirmReanalyseYes: "Sì, analizza di nuovo",
  libraryConfirmReanalyseNo: "No, lascia così",
  libraryOptions: "Opzioni",
  libraryOptionsClose: "Chiudi",
  libraryPage: (page, pages) => `Pagina ${page} di ${pages}`,
  libraryPreviousPage: "Pagina precedente",
  libraryNextPage: "Pagina successiva",
  libraryTabMine: "I miei balli",
  libraryTabCommunity: "Dai colleghi",
  communityLoading: "Carico i balli dei colleghi…",
  communityUnreachable: "Non riesco a raggiungere i dati condivisi. I tuoi balli funzionano come sempre.",
  communityRetry: "Riprova",
  communityKeyRefused:
    "Il codice di questo computer non è più valido. Chiedi un nuovo codice e inseriscilo dal menu → Dati condivisi.",
  communityEmpty: "Nessun ballo condiviso dai colleghi per questa versione del gioco.",
  communityMine: "Già tuo",
  communitySharedOn: (date) => `Condiviso il ${date}`,
  communityDownloads: (count) =>
    count === 0 ? "non ancora scaricato" : count === 1 ? "scaricato 1 volta" : `scaricato ${count} volte`,

  preparingTitle: "Preparo il video…",
  reanalysingTitle: "Analizzo di nuovo il video…",
  preparationStarting: "Inizio…",
  downloading: "Scarico il video",
  downloadedOf: (downloaded, total) => `${downloaded} di ${total}`,
  preparingPoseModels: "Preparo il riconoscimento dei movimenti",
  preparingPoseModelsDetail: "La prima volta può volerci qualche minuto",
  lookingUpSharedAnalysis: "Cerco i passi nei dati condivisi…",
  downloadingSharedAnalysis: "Scarico i passi studiati da un collega",
  extracting: "Studio i passi del ballerino",
  extractedOf: (reached, duration) => `${reached} di ${duration}`,
  cancel: "Annulla",
  cancelling: "Annullo…",
  cancelPreparationQuestion: "Annullare la preparazione?",
  cancelPreparationWarning: "Per ballare questo video bisognerà prepararlo di nuovo da capo.",
  cancelPreparationNo: "No, continua",
  cancelPreparationYes: "Sì, annulla",
  loadingLibraryTitle: "Carico il ballo…",
  loadingCommunityTitle: "Carico il ballo dai colleghi…",
  videoFetched: "Video pronto",
  timeLeftEstimating: "Calcolo quanto manca…",
  timeLeftAlmost: "Quasi pronto!",
  timeLeftUnderMinute: "Manca meno di un minuto",
  timeLeftMinutes: (minutes) => (minutes === 1 ? "Manca circa un minuto" : `Mancano circa ${minutes} minuti`),
  timeLeftOverHour: "Manca più di un'ora",
  loadingLeaveOpen: "Puoi lasciare l'app aperta e fare altro. La prossima volta il video sarà subito pronto nella libreria.",
  loadingLibraryHint: "I passi sono già studiati: manca poco.",

  readyTitle: "Pronti a ballare!",
  videoLength: (duration) => `Durata del video: ${duration}`,
  fromStore: "Passi già studiati in precedenza",
  fromColleagues: "Passi studiati da un collega: controlla chi seguiamo",
  carriedOverAll: "Passi studiati di nuovo: le tue scelte sono rimaste",
  carriedOverReferenceLost:
    "Passi studiati di nuovo: non ho ritrovato il ballerino che seguivi, controlla chi seguire",
  carriedOverJoinsDropped: (count) =>
    count === 1
      ? "Un'unione di carte non è stata ritrovata: controlla le carte dello stesso ballerino"
      : `${count} unioni di carte non sono state ritrovate: controlla le carte dello stesso ballerino`,
  carriedOverPlayerDancersDropped: (count) =>
    count === 1
      ? "Un giocatore seguiva un ballerino che non ho ritrovato: ora segue quello scelto sopra"
      : `${count} giocatori seguivano ballerini che non ho ritrovato: ora seguono quello scelto sopra`,
  danceSegments: (segments) => `Parti da ballare: ${segments}`,
  noDanceSegments: "Non ho trovato parti da ballare: scrivi tu dove iniziare e finire.",
  restingPlayersWarning: (names) =>
    names.length === 1
      ? `Il ballerino seguito da ${names[0]} non balla in questa parte del video: ${names[0]} starà a guardare. Cambia il ballerino da seguire o dove iniziare e finire.`
      : `I ballerini seguiti da ${listOf(names, "it-IT")} non ballano in questa parte del video: staranno a guardare. Cambia i ballerini da seguire o dove iniziare e finire.`,
  restingPlayersShort: (names) =>
    names.length === 1
      ? `${names[0]} starà a guardare: controlla «Inizio e fine»`
      : `${listOf(names, "it-IT")} staranno a guardare: controlla «Inizio e fine»`,
  candidatesLegend: "Chi seguiamo?",
  candidatesHint: "Nel video ci sono più ballerini: scegli quello da imitare.",
  candidate: (number) => `Ballerino ${number}`,
  proposedCandidate: "Consigliato",
  candidateScreenTime: (duration) => `In video per ${duration}`,
  selectingCandidate: "Cambio il ballerino da seguire…",
  showEveryoneCandidates: (count) => `Mostra tutti (${count})`,
  showFewerCandidates: "Mostra meno",
  briefCandidatesHint: "Anche i ballerini che si vedono poco nel video",
  previousCandidates: "Ballerini precedenti",
  nextCandidates: "Altri ballerini",
  candidatesPage: (page, pages) => `Pagina ${page} di ${pages}`,
  samePerson: "È lo stesso ballerino",
  samePersonHint: "Unisci le carte che mostrano lo stesso ballerino, per esempio dopo un cambio di inquadratura",
  joinHint: "Tocca le carte dello stesso ballerino, poi premi Unisci.",
  joinCandidates: (count) => `Unisci (${count})`,
  cancelJoin: "Annulla",
  joinedCandidate: (parts) => `🔗 ${parts} parti unite`,
  autoJoinedCandidate: (parts) => `🔗 ${parts} inquadrature unite`,
  joinedBadge: (parts) => `🔗 ${parts} ✕`,
  separateCandidate: "Separa",
  separateCandidateHint: "Non è lo stesso ballerino: rimetti le carte separate",
  regroupingCandidates: "Aggiorno i ballerini…",
  trimLegend: "Inizio e fine (facoltativi)",
  trimStart: "Inizio",
  trimEnd: "Fine",
  trimStartPlaceholder: "Dall'inizio",
  trimEndPlaceholder: "Fino alla fine",
  trimHint:
    "← → spostano di un secondo, più veloce se tieni premuto. Invio per scrivere un tempo, come 1:30. Vuoto: tutto il video.",
  cameraLabel: "Webcam",
  camerasLoading: "Cerco le webcam…",
  noCamera: "Nessuna webcam trovata: collegane una e cerca di nuovo.",
  reloadCameras: "Cerca di nuovo",
  cameraHint:
    "La webcam che guarda chi balla. Le sue immagini non vengono mai salvate né mostrate. Hai collegato una webcam? Cerca di nuovo.",
  mirrorLegend: "Specchio",
  mirrorOn: "Acceso",
  mirrorOff: "Spento",
  mirrorOnHint:
    "Copiate il video come davanti a uno specchio: se chi balla alza il braccio sinistro, voi alzate il destro. Va bene per quasi tutti i video dei giochi di ballo.",
  mirrorOffHint:
    "Usate lo stesso braccio di chi balla: se alza il sinistro, alzate il sinistro anche voi. Per i tutorial che lo chiedono.",
  playerCount: (count) => (count === 1 ? "1 giocatore" : `${count} giocatori`),
  playersHint:
    "Ognuno balla nella sua colonna, da sinistra a destra guardando lo schermo: il Giocatore 1 è il primo a sinistra.",
  identificationLegend: "Come riconosco i giocatori?",
  byZone: "Dalla colonna",
  byBib: "Dalla pettorina",
  bibsHint:
    "Ogni giocatore indossa una pettorina di un colore diverso e può ballare dove vuole. Chi non ha la pettorina, o non viene riconosciuto, balla nella sua colonna.",
  bibColours: {
    red: "Rossa",
    orange: "Arancione",
    yellow: "Gialla",
    green: "Verde",
    blue: "Blu",
  },
  playerNamesLegend: "Chi balla?",
  playerNamesHint:
    "Un nome o un soprannome, se volete. Resta solo su questo computer e si cancella quando chiudete il gioco.",
  playerNameLabel: (number) => `Nome del giocatore ${number}`,
  bibLabel: (number) => `Pettorina del giocatore ${number}`,
  ownDancers: "Ognuno segue un ballerino diverso",
  ownDancersHint:
    "Ogni giocatore segue il suo ballerino, proposto in base a dove sta nel video: lo cambi sulla sua carta. No: tutti seguono lo stesso ballerino, quello scelto qui.",
  dancerLabel: (number) => `Chi segue il giocatore ${number}`,
  yes: "Sì",
  no: "No",
  addPlayer: "+ Aggiungi",
  addPlayerLabel: (number) => `Aggiungi il giocatore ${number}`,
  removePlayer: "− Togli",
  removePlayerLabel: (number) => `Togli il giocatore ${number}`,
  bibHint: "← → cambiano colore, tra quelli che nessun altro giocatore ha.",
  dancerHint: "← → cambiano il ballerino che il giocatore imita.",
  back: "◀ Indietro",
  leaveLobbyQuestion: "Tornare alla libreria?",
  leaveLobbyWarning:
    "Lo ritrovi nella libreria, pronto da ballare: il video resta su questo computer per 7 giorni.",
  leaveLobbyNo: "No, resta",
  leaveLobbyYes: "Sì, torna alla libreria",
  danceSettings: "Impostazioni del ballo",
  danceSettingsHint: "Chi seguire, specchio, come riconosco i giocatori, webcam, inizio e fine.",
  settingsToCheck: (tabs) => `Da controllare: ${tabs.join(", ")}`,
  settingsTabs: {
    follow: "Chi seguiamo",
    mirror: "Specchio",
    players: "Giocatori",
    webcam: "Webcam",
    trim: "Inizio e fine",
  },
  followsSummary: (dancer) => `Segue: ${dancer}`,
  zonesSummary: "Ognuno nella sua colonna",
  bibsSummary: "Con le pettorine",
  wholeVideo: "Tutto il video",
  trimSummary: (start, end) =>
    start !== "" && end !== "" ? `Da ${start} a ${end}` : start !== "" ? `Da ${start}` : `Fino a ${end}`,
  start: "Si balla!",
  startingRound: "Accendo la webcam…",
  roundStopped: "Partita interrotta.",
  newVideo: "Nuovo video",

  go: "VIA!",
  roundPaused: "Pausa",
  playbackProgress: "Avanzamento del video",
  playbackPosition: (elapsed, duration) => `${elapsed} di ${duration}`,
  resume: "Riprendi",
  restart: "Ricomincia",
  quit: "Esci",
  quitQuestion: "Uscire dalla partita?",
  quitWarning: "I punti di questa partita andranno persi.",
  quitYes: "Sì, esci",
  quitNo: "No, torna al menu",
  resuming: "Pronti? Si riparte!",
  restarting: "Ricomincio…",
  tapToPlay: "▶ Fai partire il video",
  cameraStalled: "La webcam non risponde…",
  cameraFailedHint: "Metti in pausa, esci e riprova.",
  waitingForPlayer: "Ti aspetto!",
  developerLatency: (latestMs, meanMs, worstMs) =>
    `Latenza posa ${latestMs} ms · media ${meanMs} · max ${worstMs}`,
  developerNoLatency: "Latenza posa: nessuna posa",

  resultsTitle: "Che ballo!",
  player: (number) => `Giocatore ${number}`,
  place: (place) => `${place}°`,
  points: "punti",
  bestStreak: "Serie migliore",
  didNotPlay: "Non ha giocato",
  restedThroughout: "Il tuo ballerino non balla in questa parte del video",
  seenMoves: (seen, total) => `In pista per ${seen} mosse su ${total}`,
  playAgain: "Balla ancora",
  changePlayers: "Cambia giocatori",
  winner: (name) => `Vince ${name}!`,
  tie: (names) => `Pari merito: ${listOf(names, "it-IT")}!`,
  differentParts: "Avete ballato parti diverse",
  followedDancer: (dancer) => `Ha seguito: ${dancer}`,
  roundFinished: "Fine!",
  resultsNext: "Avanti ▶",
  resultsSkip: "Salta ▶▶",
  otherDance: "Altro ballo",
  replay: {
    title: "Le mosse migliori",
    named: (name) => `Ecco la mossa migliore di ${name}!`,
    numbered: (number) => `Ecco la mossa migliore del giocatore ${number}!`,
    solo: "Ecco la tua mossa migliore!",
    dancer: "Il ballerino",
    you: "Tu",
    skip: "Salta il replay",
  },
  updates: {
    check: "Cerca aggiornamenti",
    checking: "Cerco aggiornamenti…",
    upToDate: (version) =>
      version === null ? "Hai già l'ultima versione." : `Hai già l'ultima versione (${version}).`,
    offline: "Non riesco a controllare: sei offline?",
    checkFailed: "Non riesco a controllare gli aggiornamenti adesso. Riprova più tardi.",
    offerTitle: (version) => `È disponibile la versione ${version}`,
    offerQuestion: (currentVersion) =>
      `Aggiornare ora? Hai la ${currentVersion}: alla fine il gioco si riapre da solo.`,
    accept: "Sì, aggiorna",
    later: "Più tardi",
    skip: "Salta questa versione",
    downloadingTitle: (version) => `Scarico la versione ${version}…`,
    downloadingHint: "Lascia acceso il computer: alla fine il gioco si chiude e si riapre da solo.",
    installing: "Installo la nuova versione: il gioco si riapre tra poco…",
    cancel: "Annulla",
    failedTitle: "Aggiornamento non riuscito",
    failedNetwork: (currentVersion) =>
      `Il download si è interrotto: controlla la connessione e riprova più tardi dal menu. Intanto resta la versione ${currentVersion} e puoi giocare.`,
    failedOther: (currentVersion) =>
      `Non sono riuscito a installare l'aggiornamento. Nessun problema: resta la versione ${currentVersion} e puoi giocare.`,
    failedClose: "Ok",
  },
  colleagues: {
    title: "Dati condivisi",
    intro: "Non collegato. Con i dati condivisi, un video già studiato da un collega si prepara in pochi secondi.",
    invitationLabel: "Codice di invito",
    invitationPlaceholder: "https://…/#BCM…",
    pasteHint: "Inserisci il codice: incolla la riga ricevuta (Ctrl+V), poi Collega. Serve una tastiera.",
    connect: "Collega",
    connecting: "Mi collego…",
    reading: "Un momento…",
    connected: (host, label) => `Collegato come ${label} a ${host}.`,
    statusReady: "I video nuovi si cercano prima qui.",
    statusUnreachable: "Non raggiungibile adesso: per qualche minuto i video si studiano su questo computer.",
    statusKeyRefused: "Il server non riconosce più questo codice: incollane uno nuovo.",
    sharing: "Condividi i passi studiati",
    sharingHint: "Solo i passi dei video di YouTube: mai la webcam, i ragazzi o i video.",
    disconnect: "Scollega questo computer",
    disconnectQuestion: "Scollegare questo computer dai dati condivisi?",
    disconnectNo: "No",
    disconnectYes: "Sì, scollega",
    disconnected: "Computer scollegato dai dati condivisi.",
    invalidInvitation: "Il codice non è completo: copia tutta la riga ricevuta, da https:// alla fine.",
    unreachable: "Non riesco a raggiungere il server. Controlla la connessione e riprova.",
    keyRefused: "Il server non riconosce questo codice: chiedine uno nuovo.",
    incompatible: "A questo indirizzo non ci sono dati condivisi adatti a questa versione del gioco.",
    notSaved: "Non riesco a salvare il collegamento su questo computer.",
    failed: "Qualcosa non ha funzionato. Riprova.",
  },
  levels: { perfect: "Perfetto", good: "Bene", ok: "Ok", miss: "Mancato" },
  funTitles: {
    flawless: "Nessuna mossa persa",
    onFire: "Serie infuocata",
    rhythmStar: "Stella del ritmo",
    smoothMover: "Che stile!",
    stepByStep: "Passo dopo passo",
    fullOfEnergy: "Energia da vendere",
    warmedUp: "Riscaldamento fatto!",
  },

  errors: {
    notImplemented: "Questa parte del gioco non è ancora pronta.",
    invalidRequest: "Qualcosa non ha funzionato. Riprova.",
    invalidUrl: "Questo non è un indirizzo web: copialo dalla barra del browser (inizia con https://).",
    invalidTrim:
      "Inizio e fine non vanno bene: la fine deve venire dopo l'inizio, ed entrambi dentro il video.",
    invalidSettings: "Un'impostazione della partita non è valida.",
    busy: "Sto ancora lavorando: aspetta che finisca, oppure annulla.",
    cancelled: "Preparazione annullata.",
    videoUnsupported: "Da questo indirizzo non riesco a prendere un video.",
    videoUnavailable:
      "Questo video non si può scaricare: è privato, rimosso, bloccato o vietato ai minori.",
    network: "La connessione a internet si è interrotta. Controlla la rete e riprova.",
    downloadRefused:
      "Il sito del video per ora non lascia scaricarlo: succede quando lo stesso video viene scaricato molte volte di fila. Aspetta qualche minuto e riprova: i passi già studiati restano salvati.",
    toolMissing: "Manca un programma che serve al gioco (yt-dlp o ffmpeg): va installato.",
    downloadFailed: "Il download non è riuscito. Riprova tra poco.",
    videoUnreadable: "Il video scaricato non si riesce a leggere. Prova con un altro video.",
    poseModelUnavailable:
      "Non riesco a caricare il riconoscimento dei movimenti. La prima volta serve internet.",
    poseEstimationFailed: "Il riconoscimento dei movimenti si è bloccato. Riprova.",
    noDancerFound: "In questo video non ho trovato nessuno che balla. Prova con un altro video.",
    extractionFailed: "Non sono riuscito a studiare i passi di questo video. Riprova o scegline un altro.",
    noChoreography: "Prima prepara un video.",
    storeUnavailable: "Non riesco a modificare i balli già preparati. Riprova.",
    noDanceSegment: "Non c'è niente da ballare: scrivi tu dove iniziare e finire.",
    cameraNotFound: "Non trovo la webcam. Collegala e premi «Cerca di nuovo».",
    cameraUnavailable: "La webcam è occupata da un altro programma. Chiudilo e riprova.",
    cameraFailed: "La webcam ha smesso di funzionare. Controlla il cavo e riprova.",
    internal: "C'è stato un errore imprevisto. Riprova.",
    updateFailed: "Non sono riuscito ad aggiornare il gioco: resta la versione di prima.",
    invalidInvitation: "Il codice non è completo: copia tutta la riga ricevuta, da https:// alla fine.",
    accessKeyRefused: "Il server dei dati condivisi non riconosce questo codice: chiedine uno nuovo.",
    serverIncompatible: "A questo indirizzo non ci sono dati condivisi adatti a questa versione del gioco.",
    emptyUrl: "Incolla prima l'indirizzo di un video.",
    trimText: "Scrivi i tempi come 1:30 oppure in secondi, come 90.",
    nameTooLong: `Un nome è troppo lungo: al massimo ${MAX_PLAYER_NAME_LENGTH} caratteri.`,
  },
};

const english: Strings = {
  language: "en",
  locale: "en-GB",
  appName: "Ballaconme",
  otherLanguage: "Italiano",
  promptBarLabel: "Keys",
  prompts: {
    confirm: "Confirm",
    dance: "Dance",
    next: "Next",
    type: "Type",
    submit: "Send",
    done: "Done",
    change: "Change",
    options: "Options",
    separate: "Separate",
    page: "Page",
    tab: "Tab",
    settings: "Settings",
    back: "Back",
    cancel: "Cancel",
    close: "Close",
    no: "No",
    resume: "Resume",
    menu: "Menu",
    skip: "Skip",
    library: "Library",
    dances: "Dances",
    pause: "Pause",
  },
  keyNames: { pageUp: "PgUp", pageDown: "PgDn", space: "Space" },
  padButtons: { south: "Bottom button", east: "Right button", west: "Left button" },
  gameMenuTitle: "Menu",
  gameMenuResume: "Continue",
  fullscreenSetting: "Full screen",
  quitGame: "Quit the game",
  freeSpace: (size) => (size === null ? "Free up space" : `Free up space (${size})`),
  freeSpaceQuestion: (size) =>
    `Delete the videos saved on this computer (${size})? The prepared dances stay: each video is downloaded again when you dance it.`,
  freeSpaceYes: "Yes, free it",
  freeSpaceNo: "No, keep them",
  freeSpaceWorking: "Freeing up space…",
  freeSpaceDone: (size) => `${size} freed.`,
  freeSpaceNothing: "No videos saved: the space is already free.",
  freeSpaceFailed: "The space could not be freed. Try again later.",
  appVersion: (version) => `Version ${version}`,

  urlLabel: "Paste the address of the video",
  urlPlaceholder: "https://www.youtube.com/watch?v=…",
  prepare: "Get ready",

  libraryTitle: "Dances prepared before",
  libraryLoading: "Loading the dances prepared before…",
  libraryEmpty:
    "The videos you prepare will show up here: you can dance them again without pasting the address. Paste the address of the first one above.",
  librarySearch: "Search by title",
  libraryNoMatch: "No dance matches the search.",
  libraryDuration: (duration) => `Length ${duration}`,
  libraryPeople: (count, rank) =>
    count === 1 ? "1 dancer" : `Follows Dancer ${rank} of ${count}`,
  libraryMirror: (mirrored) => (mirrored ? "Mirror on" : "Mirror off"),
  libraryParts: (count) =>
    count === 0
      ? "No parts to dance found"
      : count === 1
        ? "1 part to dance"
        : `${count} parts to dance`,
  libraryPreparedOn: (date) => `Prepared on ${date}`,
  libraryDancedToday: "Danced today",
  libraryDancedYesterday: "Danced yesterday",
  libraryDancedDaysAgo: (days) => `Danced ${days} days ago`,
  libraryDancedOn: (date) => `Danced on ${date}`,
  libraryDance: "Dance",
  libraryReady: "Ready",
  libraryReadyHint: "ready, no download",
  libraryDelete: "Delete",
  libraryConfirmDelete: (title) =>
    `Delete “${title}”? The learnt moves will be lost: dancing it again means learning them from scratch.`,
  libraryConfirmYes: "Yes, delete",
  libraryConfirmNo: "No, keep it",
  libraryDeleting: "Deleting…",
  libraryCopyLink: "Copy link",
  libraryLinkCopied: "Link copied",
  libraryCopyLinkByHand: "Copy the link from here:",
  libraryReanalyse: "Analyse again",
  libraryConfirmReanalyse: (title, duration, cached) =>
    `Analyse “${title}” again? ${cached ? "The video is already on this computer:" : "The video is downloaded again and"} learning the moves takes about as long as the video (${duration}). Your choices (whom to follow, mirror, joined cards) are kept where possible.`,
  libraryConfirmReanalyseYes: "Yes, analyse again",
  libraryConfirmReanalyseNo: "No, leave it",
  libraryOptions: "Options",
  libraryOptionsClose: "Close",
  libraryPage: (page, pages) => `Page ${page} of ${pages}`,
  libraryPreviousPage: "Previous page",
  libraryNextPage: "Next page",
  libraryTabMine: "My dances",
  libraryTabCommunity: "From colleagues",
  communityLoading: "Loading the colleagues' dances…",
  communityUnreachable: "I cannot reach the shared data. Your dances work as always.",
  communityRetry: "Try again",
  communityKeyRefused:
    "This computer's code is no longer valid. Ask for a new code and enter it from the menu → Shared data.",
  communityEmpty: "No dance shared by colleagues for this version of the game yet.",
  communityMine: "Yours",
  communitySharedOn: (date) => `Shared on ${date}`,
  communityDownloads: (count) =>
    count === 0 ? "not downloaded yet" : count === 1 ? "downloaded once" : `downloaded ${count} times`,

  preparingTitle: "Getting the video ready…",
  reanalysingTitle: "Analysing the video again…",
  preparationStarting: "Starting…",
  downloading: "Downloading the video",
  downloadedOf: (downloaded, total) => `${downloaded} of ${total}`,
  preparingPoseModels: "Getting movement recognition ready",
  preparingPoseModelsDetail: "The first time it can take a few minutes",
  lookingUpSharedAnalysis: "Looking for the moves in the shared data…",
  downloadingSharedAnalysis: "Downloading the moves a colleague learnt",
  extracting: "Learning the dancer's moves",
  extractedOf: (reached, duration) => `${reached} of ${duration}`,
  cancel: "Cancel",
  cancelling: "Cancelling…",
  cancelPreparationQuestion: "Cancel the preparation?",
  cancelPreparationWarning: "To dance this video it will have to be prepared again from the start.",
  cancelPreparationNo: "No, keep going",
  cancelPreparationYes: "Yes, cancel",
  loadingLibraryTitle: "Loading the dance…",
  loadingCommunityTitle: "Loading the dance from colleagues…",
  videoFetched: "Video ready",
  timeLeftEstimating: "Working out the time left…",
  timeLeftAlmost: "Almost ready!",
  timeLeftUnderMinute: "Less than a minute left",
  timeLeftMinutes: (minutes) => (minutes === 1 ? "About a minute left" : `About ${minutes} minutes left`),
  timeLeftOverHour: "More than an hour left",
  loadingLeaveOpen: "You can leave the app open and do something else. Next time the video is ready at once in the library.",
  loadingLibraryHint: "The moves are already learnt: almost there.",

  readyTitle: "Ready to dance!",
  videoLength: (duration) => `Video length: ${duration}`,
  fromStore: "Moves already learnt before",
  fromColleagues: "Moves learnt by a colleague: check who we follow",
  carriedOverAll: "Moves learnt again: your choices were kept",
  carriedOverReferenceLost:
    "Moves learnt again: the dancer you followed was not found again, check whom to follow",
  carriedOverJoinsDropped: (count) =>
    count === 1
      ? "A join of cards was not found again: check the cards of the same dancer"
      : `${count} joins of cards were not found again: check the cards of the same dancer`,
  carriedOverPlayerDancersDropped: (count) =>
    count === 1
      ? "A player followed a dancer who was not found again: they now follow the one chosen above"
      : `${count} players followed dancers who were not found again: they now follow the one chosen above`,
  danceSegments: (segments) => `Parts to dance: ${segments}`,
  noDanceSegments: "No parts to dance were found: write where to start and end.",
  restingPlayersWarning: (names) =>
    names.length === 1
      ? `The dancer ${names[0]} follows does not dance in this part of the video: ${names[0]} will watch. Change whom to follow or where to start and end.`
      : `The dancers ${listOf(names, "en-GB")} follow do not dance in this part of the video: they will watch. Change whom to follow or where to start and end.`,
  restingPlayersShort: (names) => `${listOf(names, "en-GB")} will watch: check "Start and end"`,
  candidatesLegend: "Who do we follow?",
  candidatesHint: "There are several dancers in the video: pick the one to copy.",
  candidate: (number) => `Dancer ${number}`,
  proposedCandidate: "Suggested",
  candidateScreenTime: (duration) => `On screen for ${duration}`,
  selectingCandidate: "Switching to the new dancer…",
  showEveryoneCandidates: (count) => `Show everyone (${count})`,
  showFewerCandidates: "Show fewer",
  briefCandidatesHint: "Also the dancers seen only briefly in the video",
  previousCandidates: "Previous dancers",
  nextCandidates: "More dancers",
  candidatesPage: (page, pages) => `Page ${page} of ${pages}`,
  samePerson: "Same dancer",
  samePersonHint: "Join the cards that show the same dancer, for example after a camera cut",
  joinHint: "Tap the cards of the same dancer, then press Join.",
  joinCandidates: (count) => `Join (${count})`,
  cancelJoin: "Cancel",
  joinedCandidate: (parts) => `🔗 ${parts} parts joined`,
  autoJoinedCandidate: (parts) => `🔗 ${parts} shots joined`,
  joinedBadge: (parts) => `🔗 ${parts} ✕`,
  separateCandidate: "Separate",
  separateCandidateHint: "Not the same dancer: split the card again",
  regroupingCandidates: "Updating the dancers…",
  trimLegend: "Start and end (optional)",
  trimStart: "Start",
  trimEnd: "End",
  trimStartPlaceholder: "From the start",
  trimEndPlaceholder: "To the end",
  trimHint:
    "← → move by a second, faster when held down. Enter to type a time, like 1:30. Empty: the whole video.",
  cameraLabel: "Webcam",
  camerasLoading: "Looking for webcams…",
  noCamera: "No webcam found: plug one in and look again.",
  reloadCameras: "Look again",
  cameraHint:
    "The webcam that watches the dancers. Its images are never saved or shown. Just plugged one in? Look again.",
  mirrorLegend: "Mirror",
  mirrorOn: "On",
  mirrorOff: "Off",
  mirrorOnHint:
    "Copy the video as if in front of a mirror: when the dancer raises their left arm, you raise your right. Best for almost every dance-game video.",
  mirrorOffHint:
    "Use the same arm as the dancer: when they raise their left arm, you raise your left too. For tutorials that ask for it.",
  playerCount: (count) => (count === 1 ? "1 player" : `${count} players`),
  playersHint:
    "Each one dances in their own column, from left to right as seen on the screen: Player 1 is the first on the left.",
  identificationLegend: "How are players told apart?",
  byZone: "By column",
  byBib: "By bib",
  bibsHint:
    "Each player wears a bib of a different colour and may dance anywhere. A player without a bib, or whose bib is not recognised, dances in their own column.",
  bibColours: {
    red: "Red",
    orange: "Orange",
    yellow: "Yellow",
    green: "Green",
    blue: "Blue",
  },
  playerNamesLegend: "Who's dancing?",
  playerNamesHint:
    "A name or a nickname, if you like. It stays on this computer only and is forgotten when the game closes.",
  playerNameLabel: (number) => `Name of player ${number}`,
  bibLabel: (number) => `Bib of player ${number}`,
  ownDancers: "Each player follows a different dancer",
  ownDancersHint:
    "Each player follows their own dancer, proposed from where they stand in the video: change it on their card. No: everyone follows the same dancer, the one chosen here.",
  dancerLabel: (number) => `Whom player ${number} follows`,
  yes: "Yes",
  no: "No",
  addPlayer: "+ Add",
  addPlayerLabel: (number) => `Add player ${number}`,
  removePlayer: "− Remove",
  removePlayerLabel: (number) => `Remove player ${number}`,
  bibHint: "← → change the colour, among those no other player wears.",
  dancerHint: "← → change the dancer the player copies.",
  back: "◀ Back",
  leaveLobbyQuestion: "Back to the library?",
  leaveLobbyWarning:
    "You will find it in the library, ready to dance: the video stays on this computer for 7 days.",
  leaveLobbyNo: "No, stay",
  leaveLobbyYes: "Yes, back to the library",
  danceSettings: "Dance settings",
  danceSettingsHint: "Whom to follow, mirror, how players are told apart, webcam, start and end.",
  settingsToCheck: (tabs) => `To check: ${tabs.join(", ")}`,
  settingsTabs: {
    follow: "Whom to follow",
    mirror: "Mirror",
    players: "Players",
    webcam: "Webcam",
    trim: "Start and end",
  },
  followsSummary: (dancer) => `Follows: ${dancer}`,
  zonesSummary: "Each in their own column",
  bibsSummary: "With bibs",
  wholeVideo: "The whole video",
  trimSummary: (start, end) =>
    start !== "" && end !== "" ? `From ${start} to ${end}` : start !== "" ? `From ${start}` : `Until ${end}`,
  start: "Let's dance!",
  startingRound: "Turning the webcam on…",
  roundStopped: "Round stopped.",
  newVideo: "New video",

  go: "GO!",
  roundPaused: "Paused",
  playbackProgress: "Video progress",
  playbackPosition: (elapsed, duration) => `${elapsed} of ${duration}`,
  resume: "Resume",
  restart: "Restart",
  quit: "Quit",
  quitQuestion: "Quit the round?",
  quitWarning: "This round's points will be lost.",
  quitYes: "Yes, quit",
  quitNo: "No, back to the menu",
  resuming: "Ready? Here we go again!",
  restarting: "Restarting…",
  tapToPlay: "▶ Start the video",
  cameraStalled: "The webcam is not responding…",
  cameraFailedHint: "Pause, quit and try again.",
  waitingForPlayer: "Waiting for you!",
  developerLatency: (latestMs, meanMs, worstMs) =>
    `Pose latency ${latestMs} ms · mean ${meanMs} · worst ${worstMs}`,
  developerNoLatency: "Pose latency: no poses yet",

  resultsTitle: "What a dance!",
  player: (number) => `Player ${number}`,
  place: (place) => `${place}${englishOrdinal(place)}`,
  points: "points",
  bestStreak: "Best streak",
  didNotPlay: "Did not play",
  restedThroughout: "Your dancer does not dance in this part of the video",
  seenMoves: (seen, total) => `On the floor for ${seen} of ${total} moves`,
  playAgain: "Dance again",
  changePlayers: "Change players",
  winner: (name) => `${name} wins!`,
  tie: (names) => `A tie: ${listOf(names, "en-GB")}!`,
  differentParts: "You danced different parts",
  followedDancer: (dancer) => `Followed: ${dancer}`,
  roundFinished: "Finish!",
  resultsNext: "Next ▶",
  resultsSkip: "Skip ▶▶",
  otherDance: "Another dance",
  replay: {
    title: "Best moves",
    named: (name) => `Here's ${name}'s best move!`,
    numbered: (number) => `Here's player ${number}'s best move!`,
    solo: "Here's your best move!",
    dancer: "The dancer",
    you: "You",
    skip: "Skip the replay",
  },
  updates: {
    check: "Check for updates",
    checking: "Checking for updates…",
    upToDate: (version) =>
      version === null ? "You have the latest version." : `You have the latest version (${version}).`,
    offline: "I can't check: are you offline?",
    checkFailed: "I can't check for updates right now. Try again later.",
    offerTitle: (version) => `Version ${version} is available`,
    offerQuestion: (currentVersion) =>
      `Update now? You have ${currentVersion}: the game opens again by itself when done.`,
    accept: "Yes, update",
    later: "Later",
    skip: "Skip this version",
    downloadingTitle: (version) => `Downloading version ${version}…`,
    downloadingHint: "Keep the computer on: when done, the game closes and opens again by itself.",
    installing: "Installing the new version: the game opens again shortly…",
    cancel: "Cancel",
    failedTitle: "The update did not work",
    failedNetwork: (currentVersion) =>
      `The download broke off: check the connection and try again later from the menu. Meanwhile version ${currentVersion} stays and you can play.`,
    failedOther: (currentVersion) =>
      `I could not install the update. No problem: version ${currentVersion} stays and you can play.`,
    failedClose: "OK",
  },
  colleagues: {
    title: "Shared data",
    intro: "Not connected. With the shared data, a video a colleague already learnt is ready in a few seconds.",
    invitationLabel: "Invitation code",
    invitationPlaceholder: "https://…/#BCM…",
    pasteHint: "Enter the code: paste the line you received (Ctrl+V), then Connect. A keyboard is needed.",
    connect: "Connect",
    connecting: "Connecting…",
    reading: "One moment…",
    connected: (host, label) => `Connected as ${label} to ${host}.`,
    statusReady: "New videos are looked for here first.",
    statusUnreachable: "Not reachable now: for a few minutes videos are learnt on this computer.",
    statusKeyRefused: "The server no longer knows this code: paste a new one.",
    sharing: "Share the moves learnt",
    sharingHint: "Only the moves of YouTube videos: never the webcam, the students or the videos.",
    disconnect: "Disconnect this computer",
    disconnectQuestion: "Disconnect this computer from the shared data?",
    disconnectNo: "No",
    disconnectYes: "Yes, disconnect",
    disconnected: "This computer is disconnected from the shared data.",
    invalidInvitation: "The code is not complete: copy the whole line you received, from https:// to the end.",
    unreachable: "The server cannot be reached. Check the connection and try again.",
    keyRefused: "The server does not know this code: ask for a new one.",
    incompatible: "There is no shared data for this version of the game at this address.",
    notSaved: "The connection cannot be saved on this computer.",
    failed: "Something went wrong. Try again.",
  },
  levels: { perfect: "Perfect", good: "Good", ok: "OK", miss: "Miss" },
  funTitles: {
    flawless: "Not a move missed",
    onFire: "On fire",
    rhythmStar: "Rhythm star",
    smoothMover: "Smooth mover",
    stepByStep: "Step by step",
    fullOfEnergy: "Full of energy",
    warmedUp: "Warmed up!",
  },

  errors: {
    notImplemented: "This part of the game is not ready yet.",
    invalidRequest: "Something went wrong. Try again.",
    invalidUrl: "This is not a web address: copy it from the browser's address bar (it starts with https://).",
    invalidTrim:
      "The start and end do not fit: the end must come after the start, and both inside the video.",
    invalidSettings: "A round setting is not valid.",
    busy: "Still working: wait for it to finish, or cancel.",
    cancelled: "Preparation cancelled.",
    videoUnsupported: "No video can be taken from this address.",
    videoUnavailable:
      "This video cannot be downloaded: it is private, removed, blocked or age-restricted.",
    network: "The internet connection dropped. Check the network and try again.",
    downloadRefused:
      "The video site will not let the video be downloaded for now: it happens when the same video is downloaded many times in a row. Wait a few minutes and try again: the moves already learnt stay saved.",
    toolMissing: "A program the game needs (yt-dlp or ffmpeg) is missing: it must be installed.",
    downloadFailed: "The download failed. Try again in a moment.",
    videoUnreadable: "The downloaded video cannot be read. Try another video.",
    poseModelUnavailable:
      "Movement recognition cannot be loaded. The first time it needs the internet.",
    poseEstimationFailed: "Movement recognition got stuck. Try again.",
    noDancerFound: "Nobody dancing was found in this video. Try another video.",
    extractionFailed: "The moves of this video could not be learnt. Try again or pick another one.",
    noChoreography: "Get a video ready first.",
    storeUnavailable: "The dances prepared before cannot be changed. Try again.",
    noDanceSegment: "There is nothing to dance: write where to start and end.",
    cameraNotFound: "The webcam cannot be found. Plug it in and press “Look again”.",
    cameraUnavailable: "Another program is using the webcam. Close it and try again.",
    cameraFailed: "The webcam stopped working. Check its cable and try again.",
    internal: "Something unexpected went wrong. Try again.",
    updateFailed: "The game could not be updated: the version you had stays.",
    invalidInvitation: "The code is not complete: copy the whole line you received, from https:// to the end.",
    accessKeyRefused: "The shared data server does not know this code: ask for a new one.",
    serverIncompatible: "There is no shared data for this version of the game at this address.",
    emptyUrl: "Paste the address of a video first.",
    trimText: "Write times like 1:30, or in seconds, like 90.",
    nameTooLong: `A name is too long: ${MAX_PLAYER_NAME_LENGTH} characters at most.`,
  },
};

const STRINGS: Readonly<Record<Language, Strings>> = { it: italian, en: english };

/** `names` as a list in `locale`: "Anna, Luca e Sara". */
function listOf(names: readonly string[], locale: string): string {
  return new Intl.ListFormat(locale, { style: "long", type: "conjunction" }).format(names);
}

/** The English ordinal suffix of `place`: 1st, 2nd, 3rd, 4th, 11th, 21st… */
function englishOrdinal(place: number): string {
  const tens = Math.abs(place) % 100;
  if (tens >= 11 && tens <= 13) {
    return "th";
  }
  return ["th", "st", "nd", "rd"][Math.abs(place) % 10] ?? "th";
}

/** The texts of `language`. */
export function stringsFor(language: Language): Strings {
  return STRINGS[language];
}

/** Whether `value` names a language of the UI. */
export function isLanguage(value: unknown): value is Language {
  return typeof value === "string" && (LANGUAGES as readonly string[]).includes(value);
}

/**
 * The language to start in: the one chosen last time, else English when the system prefers
 * it, else Italian.
 */
export function chooseLanguage(
  stored: string | null | undefined,
  preferred: readonly string[],
): Language {
  if (isLanguage(stored)) {
    return stored;
  }
  const first = preferred[0]?.toLowerCase() ?? "";
  return first === "en" || first.startsWith("en-") ? "en" : DEFAULT_LANGUAGE;
}

/** The other language, for the language switch. */
export function otherLanguage(language: Language): Language {
  return language === "it" ? "en" : "it";
}
