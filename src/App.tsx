import { listen } from "@tauri-apps/api/event";
import {
  type Dispatch,
  type SetStateAction,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { ChevronRight } from "lucide-react";
import { Details, Info, Item } from "@/components/layout/Details";
import { Balance, BalancePanel, useGain } from "@/components/Balance";
import { WalletField } from "@/components/WalletField";
import type { OfficialCount } from "@/lib/balance";
import { checksToday, creditsToday, networkReachable, OFFLINE_AFTER_MS, Readout, readoutFor, type ReadoutState } from "@/components/Readout";
import { WorkerControls } from "@/components/WorkerControls";
import { TitleBar } from "@/components/layout/TitleBar";
import {
  ReceiptInspector,
  type ReceiptInspectorMode,
} from "@/components/proof/ReceiptInspector";
import { P2PProvider } from "@/components/providers/P2PProvider";
import { useP2P } from "@/hooks/useP2P";
import {
  type GenesisAutoCounters,
  type GenesisAutoModeSettings,
  normalizeGenesisAutoCounters,
  readGuardianObservationLedger,
  readGenesisAutoCounters,
  readGenesisAutoModeSettings,
  recordGuardianFailure,
  recordGuardianObservation,
  type GuardianObservationLedger,
  writeGenesisAutoCounters,
  writeGenesisAutoModeSettings,
} from "@/lib/genesisAutoMode";
import { pickModel, readModelChoice, saveModelChoice } from "@/lib/localModels";
import { settledWorkUnitIds } from "@/lib/receipts";
import { isTauriRuntime } from "@/lib/utils";
import {
  attemptWorkUnit,
  isStaleWorkUnitStateError,
  isWorkUnitBlocked,
  loadWorkUnitFailures,
  MAX_WORK_UNIT_FAILURES,
  NO_PAUSE,
  notePause,
  pickWorkUnit,
  saveWorkUnitFailures,
  type WorkUnitAttempt,
  type WorkUnitFailures,
  workUnitKey,
} from "@/lib/workUnitRetry";
import { useCyphesStore } from "@/store/useCyphesStore";
import type {
  AuditRuntimeProgress,
  CampaignReportSnapshot,
  GitHubAccessStatus,
  GuardianTarget,
  LocalModelList,
  NodeContribution,
  ProtocolAuditCampaign,
  RepositorySummary,
} from "@/types";

const AUDIT_SCOPE = [
  "Dependency and supply-chain risk",
  "Secrets, permissions, and exposed configuration",
  "CI workflow and repository security posture",
  "Prioritized findings with reproducible evidence",
];
const AUTO_TICK_INTERVAL_MS = 12_000;
const TELEMETRY_TICK_INTERVAL_MS = 1_000;
const RECENT_TELEMETRY_TICK_INTERVAL_MS = 5_000;
const MAX_AUTO_CAMPAIGNS_PER_DAY = 9600;
const MAX_SELF_PENDING_CONTRIBUTIONS = 25;
const PENDING_CONTRIBUTION_BASE_CREDIT = 35;
const PARSER_FALLBACK_PENDING_MULTIPLIER = 0.10;
const APP_VERSION = import.meta.env.VITE_APP_VERSION || "0.17.8";
const RUNTIME_PROVIDER_OPTIONS = ["lmstudio", "ollama"];
const MAX_LISTED_PEERS = 10;

interface GitHubRepository {
  full_name: string;
  html_url: string;
  description: string | null;
  language: string | null;
  default_branch: string;
  stargazers_count: number;
  private: boolean;
  archived?: boolean;
  message?: string;
}

interface GitHubCommit {
  sha: string;
  message?: string;
}

interface GitHubInputTarget {
  apiUrl: string;
  repoUrl: string;
  kind: "repository" | "blob" | "tree";
  pathSegments: string[];
}

interface InspectedRepository {
  repository: RepositorySummary;
  scope: string[];
  scopeText: string;
  focusPath?: string;
  focusRef?: string;
  archived?: boolean;
}

interface CockpitEvent {
  id: string;
  label: string;
  at: number;
  tone?: "info" | "success" | "warn" | "danger";
}

interface NetworkProgressStats {
  totalWorkUnits: number;
  clearedWorkUnits: number;
  totalContributions: number;
  verifiedContributions: number;
  pendingContributions: number;
  independentlyVerifiablePendingContributions: number;
  selfPendingContributions: number;
  pendingGrossCredits: number;
  pendingPenaltyCredits: number;
  parserFallbackPendingContributions: number;
  workPercent: number;
  settlementPercent: number;
}

const GITHUB_REPOSITORY_URL_ERROR =
  "Use a public GitHub repository URL, file URL, or folder URL, for example https://github.com/owner/repo.";

function parseGitHubInput(value: string): GitHubInputTarget | null {
  let parsed: URL;
  try {
    parsed = new URL(value.trim());
  } catch {
    return null;
  }
  if (!/^https:$/.test(parsed.protocol) || !/^(www\.)?github\.com$/i.test(parsed.hostname)) {
    return null;
  }
  const segments = parsed.pathname
    .replace(/\/+$/, "")
    .split("/")
    .filter(Boolean)
    .map((segment) => {
      try {
        return decodeURIComponent(segment);
      } catch {
        return segment;
      }
    });
  if (segments.length < 2) return null;
  const owner = segments[0];
  const repo = segments[1].replace(/\.git$/i, "");
  if (!owner || !repo || owner === "." || repo === ".") return null;
  const route = segments[2]?.toLowerCase();
  const kind = route === "blob" || route === "tree" ? route : "repository";
  const pathSegments = kind === "repository" ? [] : segments.slice(3);
  return {
    apiUrl: `https://api.github.com/repos/${encodeURIComponent(owner)}/${encodeURIComponent(repo)}`,
    repoUrl: `https://github.com/${owner}/${repo}`,
    kind,
    pathSegments,
  };
}

function repositoryFocusScope(
  baseScope: string[],
  repository: RepositorySummary,
  focusPath?: string,
  focusRef?: string,
) {
  if (!focusPath || !focusRef) {
    return {
      scope: baseScope,
      scopeText: baseScope.join("\n"),
    };
  }
  const focusedScope = [
    `Focused path: ${focusPath}`,
    `GitHub ref from pasted URL: ${focusRef}`,
    `Pinned commit: ${repository.commitSha}`,
    ...baseScope,
  ];
  return {
    scope: focusedScope,
    scopeText: focusedScope.join("\n"),
  };
}

function toRepositorySummary(
  repository: GitHubRepository,
  commitSha: string,
): RepositorySummary {
  return {
    fullName: repository.full_name,
    url: repository.html_url,
    description: repository.description,
    language: repository.language,
    defaultBranch: repository.default_branch,
    stars: repository.stargazers_count,
    isPrivate: repository.private,
    commitSha,
  };
}

function scopeLine(scopeText: string, prefix: string) {
  return scopeText
    .split("\n")
    .map((line) => line.trim())
    .find((line) => line.toLowerCase().startsWith(prefix.toLowerCase()))
    ?.slice(prefix.length)
    .trim();
}

function campaignFocus(campaign: ProtocolAuditCampaign) {
  return (
    scopeLine(campaign.scopeText, "Focused path:") ||
    scopeLine(campaign.scopeText, "Focused file:") ||
    "Full repository"
  );
}

function compactAuditBrief(brief?: string | null) {
  const normalized = (brief || "WHY. Node coordinates signed work for this pinned public repository.")
    .replace(/\s+/g, " ")
    .trim();
  const sentences = normalized.match(/[^.!?]+[.!?]+/g);
  return sentences ? sentences.slice(0, 2).join(" ").trim() : normalized;
}

function githubPauseEventLabel(status: GitHubAccessStatus) {
  const until = status.retryAt ? ` until ${new Date(status.retryAt).toLocaleTimeString()}` : "";
  const reason = /rate limit/i.test(status.message) ? "rate limit" : status.message.replace(/\s+/g, " ").trim();
  return `GitHub paused${until}: ${reason}; add token for higher quota`;
}

function shortCommit(commitSha: string) {
  return commitSha ? commitSha.slice(0, 7).toUpperCase() : "UNPINNED";
}

function cockpitEventLabel(phase: string) {
  const normalized = phase.toLowerCase();
  if (normalized.includes("quality deduction") || normalized.includes("parser fallback")) return phase;
  if (normalized.includes("reading pinned github")) return "Fetched scoped files";
  if (normalized.includes("building model prompt")) return "Built audit prompt";
  if (normalized.includes("running local model")) return "Prompted local model";
  if (normalized.includes("parsing")) return "Parsed findings";
  if (normalized.includes("signing")) return "Signed contribution";
  if (normalized.includes("complete")) return "Audit skill complete";
  if (normalized.includes("preparing")) return "Loaded audit skill";
  return phase;
}

function cockpitEventTone(phase: string): CockpitEvent["tone"] {
  const normalized = phase.toLowerCase();
  if (normalized.includes("quality deduction") || normalized.includes("parser fallback")) return "danger";
  return "info";
}

function percentComplete(done: number, total: number) {
  if (total <= 0) return 0;
  return Math.max(0, Math.min(100, Math.round((done / total) * 100)));
}

function formatCreditAmount(value: number) {
  return Number.isInteger(value) ? String(value) : value.toFixed(1);
}

function isParserFallbackContribution(contribution: NodeContribution) {
  const proof = contribution.cognitionProof ?? contribution.defenseProof;
  if (proof?.quality?.parserFallback) return true;
  if (contribution.findings.length > 0) return false;
  const notes = contribution.notesMarkdown || "";
  if (notes.includes("CYPHES parser note: model output was not valid structured JSON")) return true;
  if (contribution.commands?.some((command) => command.toLowerCase().includes("structured parse failed"))) {
    return true;
  }
  return Boolean(contribution.coverage?.some(
    (coverage) =>
      coverage.area.toLowerCase() === "local model output" &&
      coverage.status.toLowerCase() === "needs_review",
  ));
}

function pendingPenaltyForContribution(contribution: NodeContribution) {
  if (!isParserFallbackContribution(contribution)) return 0;
  return PENDING_CONTRIBUTION_BASE_CREDIT * (1 - PARSER_FALLBACK_PENDING_MULTIPLIER);
}

function repositoryFullNameFromGitHubUrl(value: string) {
  const target = parseGitHubInput(value);
  if (!target) return "";
  const segments = new URL(target.repoUrl).pathname.split("/").filter(Boolean);
  return segments.slice(0, 2).join("/");
}

function campaignIncludesGuardianTarget(campaign: ProtocolAuditCampaign, target: GuardianTarget) {
  const targetMarker = `Guardian target: ${target.targetId}`;
  if (campaign.auditBriefText?.includes(targetMarker)) return true;
  const fullName = repositoryFullNameFromGitHubUrl(target.repoUrl).toLowerCase();
  return (
    fullName.length > 0 &&
    campaign.repository.fullName.toLowerCase() === fullName &&
    campaign.scopeText.trim() === target.scopeText.trim()
  );
}

function isRecentGuardianFailure(observedAt?: string) {
  if (!observedAt) return false;
  const observedMs = Date.parse(observedAt);
  if (!Number.isFinite(observedMs)) return false;
  return Date.now() - observedMs < 24 * 60 * 60 * 1000;
}

function isGitHubBackoffError(message: string) {
  return /github paused|rate limit/i.test(message);
}

function requestedByLocalNode(campaign: ProtocolAuditCampaign, agentId: string) {
  return Boolean(agentId && campaign.requesterAgentId === agentId);
}

function updateAutoCounter(
  setAutoCounters: Dispatch<SetStateAction<GenesisAutoCounters>>,
  updater: (current: GenesisAutoCounters) => GenesisAutoCounters,
) {
  setAutoCounters((current) => {
    const next = updater(normalizeGenesisAutoCounters(current));
    writeGenesisAutoCounters(next);
    return next;
  });
}

function guardianEpochKey(targetCursor: number, targetCount: number) {
  const size = Math.max(1, targetCount);
  const round = Math.floor(Math.max(0, targetCursor) / size) + 1;
  return `epoch-${round}`;
}

function AppContent() {
  const p2p = useP2P();
  const [, setActionJobId] = useState<string | null>(null);
  const [savedChoice] = useState(() => readModelChoice(() => window.localStorage, RUNTIME_PROVIDER_OPTIONS));
  const modelChoice = useRef(savedChoice);
  const [, setShownChoice] = useState(savedChoice);
  const [runtimeProvider, setRuntimeProvider] = useState(savedChoice?.provider || "lmstudio");
  const [runtimeModels, setRuntimeModels] = useState<string[]>([]);
  const [runtimeModel, setRuntimeModel] = useState("");
  const [runtimeStatus, setRuntimeStatus] = useState<LocalModelList | null>(null);
  const [githubAccessStatus, setGitHubAccessStatus] = useState<GitHubAccessStatus | null>(null);
  const [, setRuntimeProgress] = useState<Record<string, AuditRuntimeProgress>>({});
  const [latestRuntimeProgress, setLatestRuntimeProgress] = useState<AuditRuntimeProgress | null>(null);
  const [latestRuntimeEventAt, setLatestRuntimeEventAt] = useState(Date.now());
  const [, setRuntimeStartedAt] = useState<number | null>(null);
  const [telemetryTick, setTelemetryTick] = useState(Date.now());
  const [, setRunningWorkUnitId] = useState<string | null>(null);
  const [cockpitEvents, setCockpitEvents] = useState<CockpitEvent[]>([
    { id: "boot", label: "Runtime standby", at: Date.now() },
  ]);
  const [guardianTargets, setGuardianTargets] = useState<GuardianTarget[]>([]);
  const [autoMode, setAutoMode] = useState<GenesisAutoModeSettings>(() =>
    readGenesisAutoModeSettings(),
  );
  const [autoCounters, setAutoCounters] = useState<GenesisAutoCounters>(() =>
    readGenesisAutoCounters(),
  );
  const [guardianLedger, setGuardianLedger] = useState<GuardianObservationLedger>(() =>
    readGuardianObservationLedger(),
  );
  const [, setAutoBusy] = useState(false);
  const [, setAutoPulse] = useState("Autonomous guardian loop starting.");
  const [lastRunError, setLastRunError] = useState<string | null>(null);
  const workerPause = useRef(NO_PAUSE);
  const [pausedUntil, setPausedUntil] = useState(0);
  const runtimeStartedAtRef = useRef<number | null>(null);
  const lastPhaseRef = useRef("");
  const autoBusyRef = useRef(false);
  // Loaded lazily on first use, not on every render.
  const workUnitFailuresRef = useRef<WorkUnitFailures | null>(null);

  function workUnitFailures() {
    if (!workUnitFailuresRef.current) {
      workUnitFailuresRef.current = loadWorkUnitFailures(window.localStorage, Date.now());
    }
    return workUnitFailuresRef.current;
  }

  function workUnitBlocked(campaignId: string, workUnitId: string) {
    return isWorkUnitBlocked(workUnitFailures(), workUnitKey(campaignId, workUnitId), Date.now());
  }

  const discoveryRequest = useRef(0);
  const discoveryFloor = useRef(0);
  const switchingProvider = useRef(false);
  // Until a model turns up or someone picks a provider, look at every provider.
  const searchAllProviders = useRef(!savedChoice);
  const lastAutoTickAtRef = useRef(0);
  const lastAutoPulseRef = useRef("");
  const lastGitHubPauseRef = useRef("");

  const nodeStatus = useCyphesStore((state) => state.nodeStatus);
  const nodeError = useCyphesStore((state) => state.nodeError);
  const agentId = useCyphesStore((state) => state.agentId);
  const peerCount = useCyphesStore((state) => state.peerCount);
  const peerIds = useCyphesStore((state) => state.peerIds);
  const networkInfo = useCyphesStore((state) => state.networkInfo);
  const campaigns = useCyphesStore((state) => state.campaigns);
  const networkSummary = useCyphesStore((state) => state.networkSummary);
  const creditSummary = useCyphesStore((state) => state.creditSummary);
  const notice = useCyphesStore((state) => state.notice);
  const setNotice = useCyphesStore((state) => state.setNotice);
  const [campaignSnapshots, setCampaignSnapshots] = useState<Record<string, CampaignReportSnapshot>>({});
  // For the receipt inspector, read together with their credits. Null until the first read.
  const [receiptSnapshots, setReceiptSnapshots] = useState<Record<string, CampaignReportSnapshot> | null>(null);
  const [receiptInspectorMode, setReceiptInspectorMode] = useState<ReceiptInspectorMode | null>(null);
  const receiptInspectorOpen = receiptInspectorMode !== null;

  const runtimeProviderLabel = runtimeProvider === "ollama" ? "Ollama" : "LM Studio";
  const runtimeActive = Boolean(
    latestRuntimeProgress &&
    latestRuntimeProgress.progress > 0 &&
    latestRuntimeProgress.progress < 100,
  );
  const runtimeRecentlyFinished = Boolean(
    latestRuntimeProgress?.progress === 100 && telemetryTick - latestRuntimeEventAt < 8 * 60_000,
  );
  const currentProgress = latestRuntimeProgress?.progress || 0;
  const measuredTokensPerSecond = latestRuntimeProgress?.tokensPerSecond || 0;
  const currentTokensPerSecond = measuredTokensPerSecond;
  const hasPendingCredit = runtimeActive || runtimeRecentlyFinished;
  const pendingReceiptMeter = hasPendingCredit ? Math.min(35, Math.max(1, Math.round(currentProgress * 0.35))) : 0;
  const normalizedAutoCounters = normalizeGenesisAutoCounters(autoCounters);
  const networkProgress = useMemo<NetworkProgressStats>(() => {
    if (networkSummary) {
      return {
        totalWorkUnits: networkSummary.totalWorkUnits,
        clearedWorkUnits: networkSummary.clearedWorkUnits,
        totalContributions: networkSummary.totalContributions,
        verifiedContributions: networkSummary.verifiedContributions,
        pendingContributions: networkSummary.pendingContributions,
        independentlyVerifiablePendingContributions:
          networkSummary.independentlyVerifiablePendingContributions,
        selfPendingContributions: networkSummary.selfPendingContributions,
        pendingGrossCredits: networkSummary.pendingGrossCredits,
        pendingPenaltyCredits: networkSummary.pendingPenaltyCredits,
        parserFallbackPendingContributions: networkSummary.parserFallbackPendingContributions,
        workPercent: networkSummary.workPercent,
        settlementPercent: networkSummary.settlementPercent,
      };
    }
    return Object.values(campaignSnapshots).reduce((stats, snapshot) => {
      const verified = new Set(snapshot.verifications.map((item) => item.targetContributionId));
      // Work units the network already settled with someone else's accepted
      // contribution. Our own unverified contribution for such a unit is
      // superseded and can never get an independent verification, so it must
      // not count as backpressure or the node pauses forever after forking off
      // and rejoining.
      const settled = settledWorkUnitIds(snapshot);
      const totalContributions = snapshot.contributions.length;
      const verifiedContributions = snapshot.contributions.filter((item) => verified.has(item.contributionId)).length;
      const pendingContributions = snapshot.contributions.filter(
        (item) =>
          !verified.has(item.contributionId) &&
          !settled.has(item.workUnitId),
      );
      const independentlyVerifiablePendingContributions = pendingContributions.filter(
        (item) => item.workerAgentId !== agentId,
      );
      const selfPendingContributions = pendingContributions.filter(
        (item) => item.workerAgentId === agentId,
      );
      const pendingPenaltyCredits = pendingContributions.reduce(
        (sum, contribution) => sum + pendingPenaltyForContribution(contribution),
        0,
      );
      const parserFallbackPendingContributions = pendingContributions.filter(isParserFallbackContribution).length;
      const clearedWorkUnits = snapshot.workUnits.filter(
        (unit) => !["open", "claimed"].includes(unit.status),
      ).length;
      const next = {
        totalWorkUnits: stats.totalWorkUnits + snapshot.workUnits.length,
        clearedWorkUnits: stats.clearedWorkUnits + clearedWorkUnits,
        totalContributions: stats.totalContributions + totalContributions,
        verifiedContributions: stats.verifiedContributions + verifiedContributions,
        pendingContributions: stats.pendingContributions + pendingContributions.length,
        independentlyVerifiablePendingContributions:
          stats.independentlyVerifiablePendingContributions +
          independentlyVerifiablePendingContributions.length,
        selfPendingContributions: stats.selfPendingContributions + selfPendingContributions.length,
        pendingGrossCredits: stats.pendingGrossCredits + pendingContributions.length * PENDING_CONTRIBUTION_BASE_CREDIT,
        pendingPenaltyCredits: stats.pendingPenaltyCredits + pendingPenaltyCredits,
        parserFallbackPendingContributions: stats.parserFallbackPendingContributions + parserFallbackPendingContributions,
        workPercent: 0,
        settlementPercent: 0,
      };
      return {
        ...next,
        workPercent: percentComplete(next.clearedWorkUnits, next.totalWorkUnits),
        settlementPercent: percentComplete(next.verifiedContributions, next.totalContributions),
      };
    }, {
      totalWorkUnits: 0,
      clearedWorkUnits: 0,
      totalContributions: 0,
      verifiedContributions: 0,
      pendingContributions: 0,
      independentlyVerifiablePendingContributions: 0,
      selfPendingContributions: 0,
      pendingGrossCredits: 0,
      pendingPenaltyCredits: 0,
      parserFallbackPendingContributions: 0,
      workPercent: 0,
      settlementPercent: 0,
    });
  }, [agentId, campaignSnapshots, networkSummary]);
  const pendingVerificationCount = networkProgress.independentlyVerifiablePendingContributions;
  const selfPendingVerificationCount = networkProgress.selfPendingContributions;
  const visibleProgress = runtimeActive || runtimeRecentlyFinished ? currentProgress : networkProgress.settlementPercent;
  const epochCompletedTargets = guardianTargets.length > 0
    ? normalizedAutoCounters.targetCursor % guardianTargets.length
    : 0;
  const epochCompletionPercent = percentComplete(epochCompletedTargets, guardianTargets.length);
  const guardianEpochLabel = guardianEpochKey(
    normalizedAutoCounters.targetCursor,
    guardianTargets.length,
  );
  const projectedPendingCredits = Math.max(
    0,
    networkProgress.pendingGrossCredits + pendingReceiptMeter - networkProgress.pendingPenaltyCredits,
  );
  const provisionalCreditTotal = creditSummary.provisionalTotal || 0;
  const activeLinkCount = nodeStatus === "online" ? peerCount : 0;
  const relayStatusLabel = networkInfo?.relay_configured
    ? networkInfo.relay_connected
      ? "relay linked"
      : "relay disconnected"
    : "network standby";
  const autoModeArmed = true;
  const workModeEnabled = autoMode.autoWorker || autoMode.questSeeder;
  const sortedCampaigns = useMemo(
    () => [...campaigns].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt)),
    [campaigns],
  );
  const campaignSummaryById = useMemo(
    () => new Map(networkSummary?.campaigns.map((summary) => [summary.campaignId, summary]) || []),
    [networkSummary],
  );
  const verifierCandidateCampaigns = useMemo(() => {
    if (!networkSummary) return sortedCampaigns;
    return sortedCampaigns.filter((campaign) => {
      const summary = campaignSummaryById.get(campaign.campaignId);
      return Boolean(
        summary &&
          (summary.independentlyVerifiablePendingContributions > 0 ||
            summary.selfPendingContributions > 0),
      );
    });
  }, [campaignSummaryById, networkSummary, sortedCampaigns]);
  const workerCandidateCampaigns = useMemo(() => {
    if (!networkSummary) return sortedCampaigns;
    return sortedCampaigns.filter((campaign) => {
      const summary = campaignSummaryById.get(campaign.campaignId);
      return Boolean(summary && (summary.openWorkUnits > 0 || summary.claimedWorkUnits > 0));
    });
  }, [campaignSummaryById, networkSummary, sortedCampaigns]);
  const liveCampaign = useMemo(() => {
    if ((runtimeActive || runtimeRecentlyFinished) && latestRuntimeProgress) {
      const active = campaigns.find(
        (campaign) => campaign.campaignId === latestRuntimeProgress.campaignId,
      );
      if (active) return active;
    }
    return sortedCampaigns[0] || null;
  }, [campaigns, latestRuntimeProgress, runtimeActive, runtimeRecentlyFinished, sortedCampaigns]);
  const liveTarget = liveCampaign
    ? guardianTargets.find((target) => campaignIncludesGuardianTarget(liveCampaign, target))
    : null;
  const nextWatchTarget =
    guardianTargets.length > 0
      ? guardianTargets[normalizedAutoCounters.targetCursor % guardianTargets.length]
      : null;
  const watchObservation = nextWatchTarget
    ? guardianLedger.targets[nextWatchTarget.targetId]
    : undefined;

  function pushCockpitEvent(label: string, tone: CockpitEvent["tone"] = "info") {
    setCockpitEvents((current) => [
      {
        id: `${Date.now()}-${Math.random().toString(16).slice(2)}`,
        label,
        at: Date.now(),
        tone,
      },
      ...current,
    ].slice(0, 7));
  }

  function pushAutoPulse(label: string, tone: CockpitEvent["tone"] = "info") {
    setAutoPulse(label);
    if (lastAutoPulseRef.current === label) return;
    lastAutoPulseRef.current = label;
    pushCockpitEvent(label, tone);
  }

  async function refreshRuntimeModels(provider = runtimeProvider, allowProviderFallback = false) {
    // A response for the previous provider must not replace the selected model.
    // A newer answer with models retires older ones. A slow server still gets its answer in.
    const request = ++discoveryRequest.current;
    let selectedProvider = provider;
    let listing = await p2p.listLocalModelModels(provider);
    if (allowProviderFallback && listing.models.length === 0) {
      for (const fallbackProvider of RUNTIME_PROVIDER_OPTIONS.filter((candidate) => candidate !== provider)) {
        const fallbackListing = await p2p.listLocalModelModels(fallbackProvider);
        // Without a usable model anywhere, a provider that at least has some can say what is wrong.
        const explains = !!fallbackListing.unusable?.length && !listing.unusable?.length;
        if (fallbackListing.models.length === 0 && !explains) continue;
        selectedProvider = fallbackProvider;
        listing = fallbackListing;
        if (fallbackListing.models.length > 0) break;
      }
    }
    if (request < discoveryFloor.current) return listing;
    if (listing.models.length > 0) {
      discoveryFloor.current = request;
      searchAllProviders.current = false;
    }
    if (selectedProvider !== provider) {
      discoveryFloor.current = discoveryRequest.current + 1;
      setRuntimeProvider(selectedProvider);
    }
    switchingProvider.current = false;
    setRuntimeStatus(listing);
    setRuntimeModels(listing.models);
    const saved = modelChoice.current?.models[selectedProvider];
    setRuntimeModel((current) => pickModel(listing.models, saved, current));
    if (selectedProvider !== provider && listing.models.length > 0) {
      pushAutoPulse(`Using ${listing.providerLabel}`, "info");
    }
    return listing;
  }

  function showProvider(provider: string) {
    discoveryFloor.current = discoveryRequest.current + 1;
    switchingProvider.current = true;
    setRuntimeStatus(null);
    setRuntimeModels([]);
    setRuntimeModel("");
    setRuntimeProvider(provider);
  }

  function chooseModel(provider: string, model: string) {
    searchAllProviders.current = false;
    modelChoice.current = saveModelChoice(() => window.localStorage, modelChoice.current, provider, model);
    setShownChoice(modelChoice.current);
  }

  // Starting the worker confirms the model on screen, unless it only stands in for the chosen one.
  function confirmModel(provider: string, model: string) {
    chooseModel(provider, modelChoice.current?.models[provider] || model);
  }

  async function enableWorkMode() {
    if (workModeEnabled) return;
    setLastRunError(null);
    let selectedModel = runtimeModel;
    let availableModels = runtimeModels;
    if (!selectedModel || availableModels.length === 0) {
      try {
        const listing = await refreshRuntimeModels(runtimeProvider);
        availableModels = listing.models;
        if (selectedModel && !availableModels.includes(selectedModel)) {
          selectedModel = "";
        }
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        pushAutoPulse(message, "warn");
        setNotice(message);
        return;
      }
    }
    if (!selectedModel && availableModels.length > 0) {
      selectedModel = pickModel(availableModels, modelChoice.current?.models[runtimeProvider], "");
      setRuntimeModel(selectedModel);
    }
    if (!selectedModel) {
      const message = `${runtimeProviderLabel} model required before Run.`;
      pushAutoPulse(message, "warn");
      setNotice(message);
      return;
    }
    confirmModel(runtimeProvider, selectedModel);
    // Pressing Start is a fresh try.
    workerPause.current = NO_PAUSE;
    setPausedUntil(0);
    setAutoMode((current) => ({
      ...current,
      autoVerifier: true,
      autoWorker: true,
      questSeeder: true,
    }));
    pushAutoPulse("Work mode enabled", "success");
    setNotice("Worker mode enabled. Receipt verification remains active.");
  }

  function stopWorkMode() {
    setAutoMode((current) => ({
      ...current,
      autoVerifier: true,
      autoWorker: false,
      questSeeder: false,
    }));
    pushAutoPulse(runtimeActive ? "Worker mode stopping after current model run" : "Worker mode stopped", "warn");
    setNotice(
      runtimeActive
        ? "Worker mode will stop after the current run finishes."
        : "Worker mode stopped. Receipt verification remains active.",
    );
  }

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    const cleanups: Array<() => void> = [];
    listen<AuditRuntimeProgress>("audit:runtime_progress", (event) => {
      if (disposed) return;
      const now = Date.now();
      if (!runtimeStartedAtRef.current || event.payload.progress <= 5) {
        runtimeStartedAtRef.current = now;
        setRuntimeStartedAt(now);
      }
      setLatestRuntimeEventAt(now);
      setLatestRuntimeProgress(event.payload);
      setRuntimeProgress((current) => ({
        ...current,
        [event.payload.campaignId]: event.payload,
      }));
      const phaseKey = `${event.payload.campaignId}:${event.payload.workUnitId}:${event.payload.phase}`;
      if (lastPhaseRef.current !== phaseKey) {
        lastPhaseRef.current = phaseKey;
        pushCockpitEvent(cockpitEventLabel(event.payload.phase), cockpitEventTone(event.payload.phase));
      }
    }).then((cleanup) => {
      cleanups.push(cleanup);
    });
    const eventListeners: Array<[string, string, CockpitEvent["tone"]]> = [
      ["audit:contribution_acknowledged", "Requester acknowledged receipt", "success"],
      ["audit:contribution_received", "Inbound contribution received", "success"],
      ["audit:verification_received", "Receipt verified; Verified ATP updated", "success"],
      ["audit:verification_acknowledged", "Credit receipt delivered", "success"],
      ["audit:verifier_liveness_resync", "Verifier resync requested", "warn"],
      ["p2p:peer_resync_requested", "Peer resync requested", "warn"],
      ["atp:delivery_failed", "Network delivery pending", "warn"],
    ];
    eventListeners.forEach(([eventName, label, tone]) => {
      listen(eventName, () => {
        if (!disposed) pushCockpitEvent(label, tone);
      }).then((cleanup) => {
        cleanups.push(cleanup);
      });
    });
    return () => {
      disposed = true;
      cleanups.forEach((cleanup) => cleanup());
    };
  }, []);

  useEffect(() => {
    if (!runtimeActive && !runtimeRecentlyFinished) return;
    const timer = window.setInterval(
      () => setTelemetryTick(Date.now()),
      runtimeActive ? TELEMETRY_TICK_INTERVAL_MS : RECENT_TELEMETRY_TICK_INTERVAL_MS,
    );
    return () => window.clearInterval(timer);
  }, [runtimeActive, runtimeRecentlyFinished]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const discover = () => refreshRuntimeModels(runtimeProvider, searchAllProviders.current)
      .catch(() => setNotice("Could not check local models. Check the local server and try again."));
    void discover();
    const timer = window.setInterval(() => {
      void discover();
    }, 15_000);
    return () => window.clearInterval(timer);
  }, [runtimeProvider]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    async function refreshGitHubStatus() {
      try {
        const status = await p2p.getGitHubAccessStatus();
        if (!disposed) setGitHubAccessStatus(status);
      } catch {
        if (!disposed) {
          setGitHubAccessStatus({
            authenticated: false,
            paused: false,
            message: "GitHub status unavailable.",
          });
        }
      }
    }
    void refreshGitHubStatus();
    const timer = window.setInterval(() => {
      void refreshGitHubStatus();
    }, 15_000);
    return () => {
      disposed = true;
      window.clearInterval(timer);
    };
  }, []);

  useEffect(() => {
    if (!githubAccessStatus?.paused) return;
    const label = githubPauseEventLabel(githubAccessStatus);
    if (lastGitHubPauseRef.current === label) return;
    lastGitHubPauseRef.current = label;
    pushCockpitEvent(label, "danger");
  }, [githubAccessStatus?.message, githubAccessStatus?.paused, githubAccessStatus?.retryAt]);

  useEffect(() => {
    p2p.listGuardianTargets()
      .then(setGuardianTargets)
      .catch((error) => {
        setAutoPulse(error instanceof Error ? error.message : String(error));
      });
  }, []);

  useEffect(() => {
    writeGenesisAutoModeSettings(autoMode);
  }, [autoMode]);

  useEffect(() => {
    const normalized = normalizeGenesisAutoCounters(autoCounters);
    if (normalized !== autoCounters) {
      setAutoCounters(normalized);
      writeGenesisAutoCounters(normalized);
    }
  }, [autoCounters]);

  useEffect(() => {
    if (!isTauriRuntime() || !receiptInspectorOpen || campaigns.length === 0) return;
    let disposed = false;
    async function refreshInspectorSnapshots() {
      const summaryByCampaign = new Map(
        networkSummary?.campaigns.map((summary) => [summary.campaignId, summary]) || [],
      );
      const recent = campaigns
        .map((campaign) => ({
          campaign,
          summary: summaryByCampaign.get(campaign.campaignId),
        }))
        .filter(({ summary }) => !summary || summary.totalContributions > 0)
        .sort((a, b) => {
          const latestA = a.summary?.latestActivityAt || Date.parse(a.campaign.updatedAt) || 0;
          const latestB = b.summary?.latestActivityAt || Date.parse(b.campaign.updatedAt) || 0;
          return latestB - latestA;
        });
      const waiting = recent.filter(({ summary }) => (summary?.pendingContributions ?? 0) > 0);
      // The same for every tab, so that the counts stay the same when someone switches.
      const candidates = [...new Set([...recent.slice(0, 14), ...waiting.slice(0, 14)])];
      const reports = await Promise.all(
        candidates.map(({ campaign }) => p2p.getCampaignReport(campaign.campaignId).catch(() => null)),
      );
      if (disposed) return;
      // Only what was just read, so that no old copy lingers. A failed read keeps the last one.
      setReceiptSnapshots((current) =>
        Object.fromEntries(
          candidates.flatMap(({ campaign: { campaignId } }, index) => {
            const snapshot = reports[index] ?? current?.[campaignId];
            return snapshot ? [[campaignId, snapshot]] : [];
          }),
        ),
      );
    }
    void refreshInspectorSnapshots();
    return () => {
      disposed = true;
    };
  }, [campaigns, networkSummary?.ledgerHead, receiptInspectorOpen]);

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 5_000);
    return () => window.clearTimeout(timer);
  }, [notice, setNotice]);

  useEffect(() => {
    if (!isTauriRuntime() || !autoModeArmed) return;
    function runThrottledAutoTick() {
      const now = Date.now();
      if (now - lastAutoTickAtRef.current < AUTO_TICK_INTERVAL_MS) return;
      lastAutoTickAtRef.current = now;
      void runGenesisAutoTick();
    }
    runThrottledAutoTick();
    const timer = window.setInterval(() => {
      runThrottledAutoTick();
    }, AUTO_TICK_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, [
    agentId,
    autoMode,
    autoModeArmed,
    campaigns,
    campaignSnapshots,
    guardianLedger,
    guardianTargets,
    networkSummary,
    normalizedAutoCounters,
    runtimeModel,
    runtimeProvider,
  ]);

  async function resolveCommit(apiUrl: string, ref: string, optional = false) {
    const commitResponse = await fetch(
      `${apiUrl}/commits/${encodeURIComponent(ref)}`,
      {
        headers: {
          Accept: "application/vnd.github+json",
        },
      },
    );
    const commit = (await commitResponse.json()) as GitHubCommit;
    if (!commitResponse.ok) {
      if (optional && commitResponse.status === 404) return null;
      throw new Error(commit.message || `GitHub could not resolve ${ref} to a commit.`);
    }
    if (!/^[0-9a-f]{40,64}$/i.test(commit.sha || "")) {
      throw new Error(commit.message || `GitHub returned an invalid commit for ${ref}.`);
    }
    return commit.sha;
  }

  async function resolveGitHubPath(
    apiUrl: string,
    repository: GitHubRepository,
    target: GitHubInputTarget,
  ) {
    if (target.kind === "repository") {
      return {
        commitSha: (await resolveCommit(apiUrl, repository.default_branch))!,
        focusPath: undefined,
        focusRef: undefined,
      };
    }

    if (target.kind === "blob" && target.pathSegments.length < 2) {
      throw new Error("That GitHub file URL is missing a branch or path.");
    }
    if (target.pathSegments.length === 0) {
      return {
        commitSha: (await resolveCommit(apiUrl, repository.default_branch))!,
        focusPath: undefined,
        focusRef: undefined,
      };
    }

    const defaultBranchSegments = repository.default_branch.split("/");
    const startsWithDefaultBranch = defaultBranchSegments.every(
      (segment, index) => target.pathSegments[index] === segment,
    );
    if (startsWithDefaultBranch) {
      const focusPath = target.pathSegments.slice(defaultBranchSegments.length).join("/");
      return {
        commitSha: (await resolveCommit(apiUrl, repository.default_branch))!,
        focusPath: focusPath || undefined,
        focusRef: repository.default_branch,
      };
    }

    const maxRefSegments =
      target.kind === "blob"
        ? Math.max(1, target.pathSegments.length - 1)
        : target.pathSegments.length;
    for (let index = maxRefSegments; index >= 1; index -= 1) {
      const focusRef = target.pathSegments.slice(0, index).join("/");
      const commitSha = await resolveCommit(apiUrl, focusRef, true);
      if (commitSha) {
        const focusPath = target.pathSegments.slice(index).join("/");
        return {
          commitSha,
          focusPath: focusPath || undefined,
          focusRef,
        };
      }
    }

    throw new Error(
      "GitHub resolved the repository. Check the branch or file path in the URL.",
    );
  }

  async function inspectRepository(url: string): Promise<InspectedRepository> {
    if (isTauriRuntime()) {
      const inspected = await p2p.inspectGithubRepository(url);
      return {
        repository: inspected.repository,
        ...repositoryFocusScope(
          AUDIT_SCOPE,
          inspected.repository,
          inspected.focusPath,
          inspected.focusRef,
        ),
        focusPath: inspected.focusPath,
        focusRef: inspected.focusRef,
        archived: inspected.archived,
      };
    }

    const target = parseGitHubInput(url);
    if (!target) {
      throw new Error(GITHUB_REPOSITORY_URL_ERROR);
    }

    const response = await fetch(target.apiUrl, {
      headers: {
        Accept: "application/vnd.github+json",
      },
    });
    const repository = (await response.json()) as GitHubRepository;

    if (!response.ok) {
      throw new Error(repository.message || "GitHub could not find that public repository.");
    }
    if (repository.private) {
      throw new Error("Private repositories are not supported in this build.");
    }

    const resolved = await resolveGitHubPath(target.apiUrl, repository, target);
    const summary = toRepositorySummary(
      repository,
      resolved.commitSha,
    );
    return {
      repository: summary,
      ...repositoryFocusScope(
        AUDIT_SCOPE,
        summary,
        resolved.focusPath,
        resolved.focusRef,
      ),
      focusPath: resolved.focusPath,
      focusRef: resolved.focusRef,
      archived: Boolean(repository.archived),
    };
  }

  function selectNextGuardianTarget() {
    if (guardianTargets.length === 0) return null;
    const startCursor = normalizedAutoCounters.targetCursor;
    for (let offset = 0; offset < guardianTargets.length; offset += 1) {
      const index = (startCursor + offset) % guardianTargets.length;
      const target = guardianTargets[index];
      const observation = guardianLedger.targets[target.targetId];
      if (isRecentGuardianFailure(observation?.lastErrorAt)) continue;
      return {
        target,
        nextCursor: startCursor + offset + 1,
      };
    }
    return null;
  }

  async function seedGuardianCampaign(target: GuardianTarget, nextCursor: number) {
    pushAutoPulse(`Watching ${target.protocolName}`, "info");
    const inspected = await inspectRepository(target.repoUrl);
    const currentEpoch = guardianEpochKey(normalizedAutoCounters.targetCursor, guardianTargets.length);
    const epochScopeLine = `Guardian epoch: ${currentEpoch}`;
    const existingCampaign = campaigns.find(
      (campaign) =>
        requestedByLocalNode(campaign, agentId) &&
        campaignIncludesGuardianTarget(campaign, target) &&
        campaign.repository.commitSha === inspected.repository.commitSha &&
        campaign.scopeText.includes(epochScopeLine),
    );
    const observation = guardianLedger.targets[target.targetId];
    const alreadySeededCommit =
      (observation?.lastSeededCommit === inspected.repository.commitSha &&
        observation?.lastSeededEpoch === currentEpoch) ||
      Boolean(existingCampaign);
    if (alreadySeededCommit) {
      const nextLedger = recordGuardianObservation(
        guardianLedger,
        target.targetId,
        inspected.repository.commitSha,
        false,
      );
      setGuardianLedger(nextLedger);
      updateAutoCounter(setAutoCounters, (current) => ({
        ...current,
        targetCursor: nextCursor,
        targetsObserved: current.targetsObserved + 1,
        unchangedTargets: current.unchangedTargets + 1,
      }));
      pushAutoPulse(`${target.protocolName} unchanged at ${shortCommit(inspected.repository.commitSha)}`, "info");
      return false;
    }
    const repositoryArchived = Boolean(inspected.archived);
    const implementationStatus = repositoryArchived
      ? "historical-archived"
      : target.implementationStatus;
    const contractScope = target.contractPaths.length > 0
      ? target.contractPaths.join(", ")
      : target.repositoryScopeStatus === "explicit-program-repository"
        ? "repository-source-tree-explicit"
        : "repository-root-needs-human-confirmation";
    const scopeSnapshot = {
      profile: "cyphes.bounty-scope-snapshot/0.1",
      capturedAt: target.bountyScopeCapturedAt || new Date().toISOString(),
      targetId: target.targetId,
      protocolName: target.protocolName,
      bountyProgramUrl: target.bountyProgramUrl || target.securityUrl || null,
      repository: inspected.repository.fullName,
      commitSha: inspected.repository.commitSha,
      repositoryScopeStatus: target.repositoryScopeStatus,
      contractScope,
      implementationStatus,
      repositoryArchived,
      reviewClass: target.reviewClass,
      impactCategories: target.impactCategories,
      assumptionsOutOfScope: target.assumptionsOutOfScope,
      humanConfirmationRequired:
        target.repositoryScopeStatus !== "explicit-program-repository" ||
        contractScope.includes("needs-human-confirmation") ||
        implementationStatus !== "current-at-snapshot",
    };
    const scopeMarkers = [
      `Bounty scope captured at: ${scopeSnapshot.capturedAt}`,
      `Repository scope status: ${scopeSnapshot.repositoryScopeStatus}`,
      `Contract scope: ${scopeSnapshot.contractScope}`,
      `Implementation status: ${scopeSnapshot.implementationStatus}`,
      `Repository archived: ${scopeSnapshot.repositoryArchived}`,
      `Review class: ${scopeSnapshot.reviewClass}`,
    ];
    const campaign = await p2p.createProtocolCampaign(
      inspected.repository,
      target.protocolName,
      [target.scopeText, ...scopeMarkers, epochScopeLine].join("\n\n"),
      target.creditBudget.toString(),
      [
        `Guardian target: ${target.targetId}`,
        epochScopeLine,
        target.auditBrief,
        `Category: ${target.category}`,
        `Chains: ${target.chains.join(", ")}`,
        `Priority score: ${target.priorityScore}`,
        `Static TVL/risk rank seed: ${target.tvlRiskRank}`,
        "Autonomous Guardian Loop: no external report submission, payout claim, or protocol contact without human approval.",
      ].join("\n\n"),
      [
        `Guardian target index tags: ${target.tags.join(", ")}`,
        `Cadence: ${target.cadence}`,
        target.docsUrl ? `Docs: ${target.docsUrl}` : "",
        target.securityUrl ? `Security reference: ${target.securityUrl}` : "",
        target.inScopeText ? `In scope: ${target.inScopeText}` : "",
        target.outOfScopeText ? `Out of scope: ${target.outOfScopeText}` : "",
        "",
        "# Dated Bounty Scope Snapshot",
        "```json",
        JSON.stringify(scopeSnapshot, null, 2),
        "```",
      ].filter(Boolean).join("\n"),
      "",
      {
        bountyUrl: target.bountyProgramUrl || target.securityUrl || "",
        impactsInScope: target.impactCategories,
        outOfScope: [
          ...target.assumptionsOutOfScope,
          target.outOfScopeText || "",
          "Program-linked repositories require human confirmation before any finding can be reportable.",
        ].filter(Boolean),
      },
    );
    const nextLedger = recordGuardianObservation(
      guardianLedger,
      target.targetId,
      inspected.repository.commitSha,
      true,
      currentEpoch,
    );
    setGuardianLedger(nextLedger);
    updateAutoCounter(setAutoCounters, (current) => ({
      ...current,
      campaignsSeeded: current.campaignsSeeded + 1,
      targetsObserved: current.targetsObserved + 1,
      targetCursor: nextCursor,
    }));
    await refreshCampaignSnapshot(campaign.campaignId);
    pushAutoPulse(`Work created: ${target.protocolName} ${shortCommit(inspected.repository.commitSha)}`, "success");
    setNotice(`Created ${target.protocolName} guardian work at ${shortCommit(inspected.repository.commitSha)}.`);
    return true;
  }

  function skipGuardianTargetForNow(target: GuardianTarget, nextCursor: number, message: string) {
    const nextLedger = recordGuardianFailure(guardianLedger, target.targetId, message);
    setGuardianLedger(nextLedger);
    updateAutoCounter(setAutoCounters, (current) => ({
      ...current,
      targetCursor: nextCursor,
      targetsObserved: current.targetsObserved + 1,
    }));
    pushAutoPulse(`Skipped ${target.protocolName}: ${message}`, "warn");
  }

  async function autoVerifyNextContribution() {
    const issued = await p2p.verifyNextPendingContribution();
    if (issued) {
      updateAutoCounter(setAutoCounters, (current) => ({
        ...current,
        verifications: current.verifications + 1,
      }));
      pushAutoPulse(`Network verifier issued +${issued.creditTotal} ATP`, "success");
      setNotice(
        `Network-verified ${issued.contributionId.slice(0, 22)}...; ${issued.creditTotal} ATP Credits issued.`,
      );
      return true;
    }

    for (const campaign of verifierCandidateCampaigns) {
      const snapshot = await refreshCampaignSnapshot(campaign.campaignId);
      const verifiedIds = new Set(snapshot.verifications.map((item) => item.targetContributionId));
      const pending = snapshot.contributions.filter(
        (item) =>
          !verifiedIds.has(item.contributionId) &&
          item.workerAgentId !== agentId,
      );
      const selfPending = snapshot.contributions.filter(
        (item) => !verifiedIds.has(item.contributionId) && item.workerAgentId === agentId,
      );
      if (pending.length === 0) {
        if (selfPending.length > 0) {
          pushAutoPulse("Awaiting independent verifier", "warn");
          setNotice("Signed contribution submitted; Verified ATP requires an independent network verifier.");
          return false;
        }
        continue;
      }
      pushAutoPulse(`Network verifier checking ${campaign.protocolName}`, "info");
      const issued: number[] = [];
      for (const contribution of pending) {
        const credits = await p2p.verifyCampaignContribution(
          contribution.contributionId,
          "accepted",
          "AUTONOMOUS_FINALITY_ACCEPTED",
          "Independent network verifier accepted the signed Cognition Proof and receipt for immediate ATP finality.",
        );
        issued.push(...credits.map((credit) => credit.total));
      }
      await refreshCampaignSnapshot(campaign.campaignId);
      updateAutoCounter(setAutoCounters, (current) => ({
        ...current,
        verifications: current.verifications + pending.length,
      }));
      const total = issued.reduce((sum, value) => sum + value, 0);
      pushAutoPulse(`Network verifier issued +${total} ATP`, "success");
      setNotice(`${pending.length} contribution${pending.length === 1 ? "" : "s"} network-verified; ${total} ATP Credits issued.`);
      return true;
    }
    if (pendingVerificationCount > 0) {
      pushAutoPulse("Verification pool available", "info");
    }
    return false;
  }

  async function autoRunWorkUnit(campaign: ProtocolAuditCampaign, workUnitId: string) {
    const actionId = `${campaign.campaignId}:${workUnitId}`;
    setActionJobId(actionId);
    setRunningWorkUnitId(workUnitId);
    const failures = workUnitFailures();
    let outcome: WorkUnitAttempt<NodeContribution>;
    try {
      // runClaimedWorkUnit never throws for a dashboard refresh after a
      // successful submission (submitThenRefresh), and attemptWorkUnit counts
      // only model-run failures, so neither consumes the unit's budget.
      outcome = await attemptWorkUnit(
        failures,
        workUnitKey(campaign.campaignId, workUnitId),
        () =>
          p2p.runClaimedWorkUnit(
            campaign.campaignId,
            workUnitId,
            runtimeProvider,
            runtimeModel,
            autoMode.maxRuntimeMinutes * 60,
          ),
        Date.now,
      );
    } finally {
      setRunningWorkUnitId(null);
      setActionJobId(null);
    }
    saveWorkUnitFailures(window.localStorage, failures, Date.now());
    // The node sends no closing progress event for a run that ended without a submission.
    if (outcome.kind !== "submitted") setLatestRuntimeProgress(null);
    workerPause.current = notePause(workerPause.current, outcome.kind, Date.now());
    setPausedUntil(workerPause.current.until);
    setLastRunError(outcome.kind === "failed" ? (outcome.error instanceof Error ? outcome.error.message : String(outcome.error)) : null);

    if (outcome.kind === "stale") {
      await refreshCampaignSnapshot(campaign.campaignId);
      pushAutoPulse(`${campaign.protocolName} claim state refreshed`, "info");
      return false;
    }
    if (outcome.kind === "failed") {
      pushAutoPulse(
        outcome.abandoned
          ? `Skipping ${workUnitId} after ${outcome.failures} failed runs`
          : `Run failed (${outcome.failures}/${MAX_WORK_UNIT_FAILURES}); retrying in 15 min`,
        "warn",
      );
      throw outcome.error;
    }
    if (outcome.kind === "gated") {
      throw outcome.error;
    }

    // Count the submission before any refresh, so a refresh error cannot drop it.
    updateAutoCounter(setAutoCounters, (current) => ({
      ...current,
      workUnits: current.workUnits + 1,
    }));
    pushAutoPulse("Auto worker submitted signed contribution", "success");
    setNotice(`Submitted ${campaign.protocolName}. Receipt ${outcome.result.receiptHash.slice(0, 19)}… is awaiting requester verification.`);
    try {
      await refreshCampaignSnapshot(campaign.campaignId);
    } catch (error) {
      console.warn("Campaign refresh after submission failed", error);
    }
    return true;
  }

  async function autoWorkerNextUnit() {
    if (!runtimeModel) {
      pushAutoPulse(`Waiting for ${runtimeProviderLabel}`, "warn");
      return false;
    }
    if (normalizedAutoCounters.workUnits >= autoMode.maxDailyWorkUnits) {
      pushAutoPulse(`Model audit cap reached (${autoMode.maxDailyWorkUnits}/day)`, "warn");
      return false;
    }

    for (const campaign of workerCandidateCampaigns) {
      const cached = campaignSnapshots[campaign.campaignId];
      const blocked = (workUnitId: string) => workUnitBlocked(campaign.campaignId, workUnitId);
      let snapshot = cached || (await refreshCampaignSnapshot(campaign.campaignId));
      let pick = pickWorkUnit(snapshot, agentId, blocked);
      // A cached snapshot can be stale both ways: a held claim may have
      // settled, or new work may have opened. Re-check against a fresh one,
      // unless it offers an open unit (claiming validates that by itself).
      if (cached && pick?.kind !== "open") {
        snapshot = await refreshCampaignSnapshot(campaign.campaignId);
        pick = pickWorkUnit(snapshot, agentId, blocked);
      }
      if (!pick) continue;
      if (pick.kind === "claim") {
        pushAutoPulse("Running claimed unit", "info");
        const worked = await autoRunWorkUnit(campaign, pick.workUnitId);
        if (worked) return true;
        continue;
      }
      const openUnit = pick.unit;
      const actionId = `${campaign.campaignId}:${openUnit.workUnitId}`;
      setActionJobId(actionId);
      try {
        pushAutoPulse(`Claiming ${openUnit.title}`, "info");
        await p2p.claimCampaignWorkUnit(campaign.campaignId, openUnit.workUnitId);
        await refreshCampaignSnapshot(campaign.campaignId);
      } catch (error) {
        if (isStaleWorkUnitStateError(error)) {
          await refreshCampaignSnapshot(campaign.campaignId);
          pushAutoPulse(`${openUnit.title} state refreshed; skipping`, "info");
          continue;
        }
        throw error;
      } finally {
        setActionJobId(null);
      }
      pushAutoPulse(`Running ${openUnit.title}`, "info");
      const worked = await autoRunWorkUnit(campaign, openUnit.workUnitId);
      if (worked) return true;
    }
    pushAutoPulse("Scanning for open work", "info");
    return false;
  }

  // False while the record keeper gives out no paid work; then the open campaigns are next.
  async function autoPaidWork() {
    try {
      const turn = await p2p.doPaidWork();
      if (turn.kind === "closed") return false;
      if (turn.kind === "waiting") {
        pushAutoPulse(`Waiting for paid work: ${turn.detail}`, "info");
        return true;
      }
      if (turn.kind === "answered")
        updateAutoCounter(setAutoCounters, (current) => ({ ...current, workUnits: current.workUnits + 1 }));
      pushAutoPulse(turn.kind === "answered" ? "Sent an answer to the record keeper" : "Checked an answer", "success");
      workerPause.current = NO_PAUSE;
      setLastRunError(null);
      return true;
    } catch (error) {
      setLatestRuntimeProgress(null);
      workerPause.current = notePause(workerPause.current, "failed", Date.now());
      setLastRunError(error instanceof Error ? error.message : String(error));
      throw error;
    } finally {
      setPausedUntil(workerPause.current.until);
    }
  }

  async function runGenesisAutoTick() {
    if (!isTauriRuntime() || !agentId || autoBusyRef.current || !autoModeArmed) return;
    autoBusyRef.current = true;
    setAutoBusy(true);
    try {
      if (autoMode.autoVerifier) {
        const verified = await autoVerifyNextContribution();
        if (verified) return;
      }
      if (workModeEnabled && Date.now() >= workerPause.current.until && (await autoPaidWork())) return;
      if (pendingVerificationCount > 0) {
        pushAutoPulse(`Verifier duty active: ${pendingVerificationCount} receipt${pendingVerificationCount === 1 ? "" : "s"} pending`, "warn");
        return;
      }
      if (selfPendingVerificationCount >= MAX_SELF_PENDING_CONTRIBUTIONS) {
        pushAutoPulse(`Awaiting verifier: ${selfPendingVerificationCount} submitted receipts pending`, "warn");
        setNotice(`New audit work is paused while ${selfPendingVerificationCount} submitted receipt${selfPendingVerificationCount === 1 ? "" : "s"} await independent verification.`);
        return;
      }
      if (!workModeEnabled) {
        pushAutoPulse("Verifier mode active", "info");
        return;
      }
      // The model list of the provider just chosen is on its way. Without it the loop would
      // skip open work and create a new campaign instead.
      if (switchingProvider.current) return;
      // Without a model this node cannot review anything, so it must not publish new campaigns either.
      if (!runtimeModel) {
        pushAutoPulse(`Waiting for ${runtimeProviderLabel}`, "warn");
        return;
      }
      if (Date.now() < workerPause.current.until) {
        pushAutoPulse("Worker paused after repeated failures", "warn");
        return;
      }
      setPausedUntil(0);
      if (autoMode.autoWorker) {
        const worked = await autoWorkerNextUnit();
        if (worked) return;
      }
      if (autoMode.questSeeder) {
        if (normalizedAutoCounters.campaignsSeeded >= MAX_AUTO_CAMPAIGNS_PER_DAY) {
          pushAutoPulse(`Campaign seed cap reached (${MAX_AUTO_CAMPAIGNS_PER_DAY}/day)`, "warn");
          return;
        }
        const selection = selectNextGuardianTarget();
        if (selection) {
          try {
            await seedGuardianCampaign(selection.target, selection.nextCursor);
          } catch (error) {
            const message = error instanceof Error ? error.message : String(error);
            if (isGitHubBackoffError(message)) throw error;
            skipGuardianTargetForNow(selection.target, selection.nextCursor, message);
          }
        }
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      pushAutoPulse(message, "warn");
      setNotice(message);
    } finally {
      autoBusyRef.current = false;
      setAutoBusy(false);
    }
  }

  async function refreshCampaignSnapshot(campaignId: string) {
    const snapshot = await p2p.getCampaignSnapshot(campaignId);
    setCampaignSnapshots((current) => ({ ...current, [campaignId]: snapshot }));
    return snapshot;
  }

  const native = isTauriRuntime();
  const reachable = networkReachable(networkInfo, peerCount);
  const [link, setLink] = useState<"starting" | "online" | "offline">("starting");
  useEffect(() => {
    if (reachable) {
      setLink("online");
      return;
    }
    const timer = window.setTimeout(() => setLink("offline"), OFFLINE_AFTER_MS);
    return () => window.clearTimeout(timer);
  }, [reachable]);
  const reviewing = runtimeActive || (runtimeRecentlyFinished && workModeEnabled);
  const active = liveCampaign?.campaignId === latestRuntimeProgress?.campaignId ? liveCampaign : null;
  const network = (
    <>
      <Item name="Connected peers">{activeLinkCount}</Item>
      {nodeStatus === "online" && peerIds.slice(0, MAX_LISTED_PEERS).map((id, index) => (
        <Item name={`Peer ${index + 1}`} key={id}>{id}</Item>
      ))}
      {nodeStatus === "online" && peerIds.length > MAX_LISTED_PEERS &&
        <Item name="Not listed">{peerIds.length - MAX_LISTED_PEERS} more</Item>}
      {networkInfo && <Item name="This computer">{networkInfo.peer_id}</Item>}
      <Item name="Relay">{relayStatusLabel}</Item>
      <Item name="Node version">{APP_VERSION}</Item>
      <Item name="Protocol">{networkInfo?.protocol || "ATP envelope v0.3"}</Item>
      <p>{nodeError || (native ? "Ed25519 identity proof · SQLite event chain · Relay and direct libp2p" : "Read-only preview. Signing and networking require the desktop app.")}</p>
    </>
  );
  const campaignDetails = liveCampaign && (
    <>
      <Item name="Repository">{liveCampaign.repository.fullName}</Item>
      <Item name="Revision">{shortCommit(liveCampaign.repository.commitSha)}</Item>
      <Item name="Scope">{campaignFocus(liveCampaign)}</Item>
      {liveTarget && <Item name="Chains">{liveTarget.chains.slice(0, 4).join(" / ")}</Item>}
      {liveTarget && <p>{compactAuditBrief(liveTarget.auditBrief)}</p>}
    </>
  );
  const activity = (
    <>
      {cockpitEvents.map(event => (
        <div className={"event " + event.tone} key={event.id}>
          <time>{new Date(event.at).toLocaleTimeString()}</time>
          <span>{event.label}</span>
        </div>
      ))}
      <details>
        <summary>Network and project details</summary>
        <Item name="Guardian index">{guardianTargets.length} targets</Item>
        <Item name={guardianEpochLabel}>{epochCompletedTargets} covered · {epochCompletionPercent}%</Item>
        <Item name="Next watch">{nextWatchTarget?.protocolName || "Loading"}</Item>
        <Item name="Path">{nextWatchTarget?.contractPaths[0] || "Repository root"}</Item>
        <Item name="Last observed">{watchObservation?.lastObservedCommit ? shortCommit(watchObservation.lastObservedCommit) : "None"}</Item>
        {watchObservation?.lastObservedAt && <Item name="Observed at">{new Date(watchObservation.lastObservedAt).toLocaleString()}</Item>}
        {campaignDetails}
      </details>
    </>
  );
  const pause = githubAccessStatus?.paused ? githubPauseEventLabel(githubAccessStatus) : null;
  const today = new Date().toDateString();
  const checks = useMemo(() => checksToday(creditSummary.allocations), [creditSummary, today]);
  const earnedToday = useMemo(() => creditsToday(creditSummary.allocations), [creditSummary, today]);
  const closeInspector = () => setReceiptInspectorMode(null);
  const chosenModel = modelChoice.current?.models[runtimeProvider];
  const missingModel = runtimeModel && chosenModel && chosenModel !== runtimeModel ? chosenModel : "";

  const credits = networkSummary ? creditSummary.total : null;
  const gain = useGain(credits);
  // Read again every minute. A count that fails its check never replaces a good one, and one
  // that has been missing for a while is not shown as if it were current.
  const [official, setOfficial] = useState<OfficialCount>(null);
  useEffect(() => {
    if (!native || !agentId) return;
    let stopped = false;
    let failures = 0;
    const read = () =>
      p2p.getOfficialCount().then(
        (count) => {
          failures = 0;
          if (!stopped) setOfficial(count);
        },
        (error) => {
          console.warn("Official count not available", error);
          if (++failures >= 5 && !stopped) setOfficial(null);
        },
      );
    void read();
    const timer = window.setInterval(read, 60_000);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [native, agentId]);
  const [balanceOpen, setBalanceOpen] = useState(false);
  const [balancePlace, setBalancePlace] = useState<HTMLButtonElement | null>(null);
  const balance = (look: { small?: boolean; tight?: boolean }) => (
    <Balance credits={credits} official={official} today={earnedToday} gain={gain} open={balanceOpen} onOpen={() => setBalanceOpen(true)}
      place={setBalancePlace} {...look} />
  );
  const readout: ReadoutState = {
    native, status: nodeStatus, offline: link === "offline", worker: workModeEnabled, checks,
    participated: !!latestRuntimeProgress || normalizedAutoCounters.workUnits > 0 ||
      creditSummary.allocations.some(item => (item.buckets?.participation ?? 0) > 0),
    returning: creditSummary.total > 0,
    held: selfPendingVerificationCount >= MAX_SELF_PENDING_CONTRIBUTIONS ? selfPendingVerificationCount : 0,
    lastRunError,
    pausedUntil,
    hasModel: !!runtimeModel, findingModels: !runtimeStatus, reviewing: runtimeActive, finished: runtimeRecentlyFinished && workModeEnabled,
    campaign: active?.protocolName, scope: active ? campaignFocus(active) : undefined,
    phase: latestRuntimeProgress?.phase,
    progress: reviewing ? visibleProgress : networkProgress.settlementPercent,
    verified: networkProgress.verifiedContributions, total: networkProgress.totalContributions,
    waiting: pendingVerificationCount,
  };

  return (
    <main className="node">
      <TitleBar network={network} activity={activity} link={link}
        balance={readoutFor(readout).percent == null ? null : balance({ small: true })} />
      <Readout state={readout} balance={tight => balance({ tight })} rated={credits !== null} details={reviewing ? <>
        <Item name="Phase">{latestRuntimeProgress?.phase}</Item>
        {active && campaignDetails}
      </> : <>
        <p>This computer checks signed receipts from other contributors, even when your worker is off.</p>
        <Item name="Ready to check">{pendingVerificationCount}</Item>
        <Item name="Waiting for another verifier">{selfPendingVerificationCount}</Item>
      </>}/>

      <WorkerControls native={native} online={nodeStatus === "online"} enabled={workModeEnabled}
        finishing={runtimeActive && !workModeEnabled} provider={runtimeProvider} listing={runtimeStatus}
        model={runtimeModel} missing={missingModel}
        onConfirm={() => confirmModel(runtimeProvider, runtimeModel)}
        onModel={model => {
          chooseModel(runtimeProvider, model);
          setRuntimeModel(model);
        }}
        onProvider={provider => {
          // Looking at another provider is not a choice yet. That takes a model.
          searchAllProviders.current = false;
          showProvider(provider);
        }}
        onCancel={provider => {
          searchAllProviders.current = !modelChoice.current;
          if (provider !== runtimeProvider) showProvider(provider);
        }}
        onCheck={() => refreshRuntimeModels(runtimeProvider)}
        onStart={enableWorkMode} onStop={stopWorkMode}>
        <section className="stats" aria-label="Node metrics">
          <Info className="stat" label={reviewing ? "Model speed" : "Checks today"} trigger={<>
            <span className="field">{reviewing ? "Speed" : "Checks today"}</span>
            <span className="measure">{reviewing ? <>{currentTokensPerSecond.toFixed(1)}<small>tok/s</small></> : credits === null ? "—" : checks.toLocaleString()}</span>
          </>}>
            {reviewing ? <p>Tokens per second measures how quickly the local model generates text. The last reported speed stays visible after a run.</p>
              : <p>{credits === null ? "Not loaded yet." : `Your computer has checked ${checks.toLocaleString()} receipt${checks === 1 ? "" : "s"} today.`} Automatic verification stays on when the AI worker is off.</p>}
          </Info>
          <button type="button" className="stat" aria-haspopup="dialog" onClick={() => setReceiptInspectorMode("verified")}>
            <span className="field">Verified credits <ChevronRight size={15}/></span>
            <span className="measure">{credits === null ? "—" : credits.toLocaleString()}</span>
          </button>
          <button type="button" className="stat" aria-haspopup="dialog" onClick={() => setReceiptInspectorMode("pending")}>
            <span className="field">Pending credits <ChevronRight size={15}/></span>
            <span className="measure">{credits === null ? "—" : formatCreditAmount(projectedPendingCredits)}</span>
          </button>
          <Info className="stat" label="Connected peers" trigger={<>
            <span className="field">Peers</span>
            <span className="measure">{activeLinkCount}
              {activeLinkCount > 0 && <span className="bars" aria-hidden="true"><i/><i/><i/><i/></span>}
            </span>
          </>}>{network}</Info>
        </section>
      </WorkerControls>

      {balanceOpen && balancePlace && (
        <BalancePanel credits={credits} official={official} today={earnedToday} anchor={balancePlace} onDismiss={() => setBalanceOpen(false)}>
          <WalletField read={p2p.getWallet} check={p2p.checkWalletAddress} name={p2p.nameWallet} />
        </BalancePanel>
      )}
      {receiptInspectorMode && (
        <Details label="Receipt inspector" onDismiss={closeInspector}>
          <ReceiptInspector
            campaigns={sortedCampaigns}
            mode={receiptInspectorMode}
            onClose={closeInspector}
            onModeChange={setReceiptInspectorMode}
            snapshots={receiptSnapshots}
            summary={credits === null ? "Not loaded yet." : receiptInspectorMode === "verified"
              ? `${creditSummary.total.toLocaleString()} verified ATP credits · ${provisionalCreditTotal} provisional. Credits record verified work and can’t be redeemed yet.`
              : `Estimated pending credits: ${formatCreditAmount(networkProgress.pendingGrossCredits)} awaiting verification + ${pendingReceiptMeter} in progress − ${formatCreditAmount(networkProgress.pendingPenaltyCredits)} in deductions.`}
          />
        </Details>
      )}
      <div className="notices">
        {nodeError && <div className="notice warning" role="alert">{nodeError}</div>}
        {pause && <div className="notice warning" role="status">{pause}</div>}
        {notice && !(pause && isGitHubBackoffError(notice)) && <div className="notice" role="status">{notice}</div>}
      </div>
    </main>
  );
}

export default function App() {
  return (
    <P2PProvider>
      <AppContent />
    </P2PProvider>
  );
}
