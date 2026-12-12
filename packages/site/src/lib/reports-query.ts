import {
  createParser,
  createSerializer,
  type inferParserType,
  parseAsInteger,
  parseAsString,
  parseAsStringLiteral,
} from "nuqs";
import { reportUrlKeys } from "./report-url-keys";
import type { ReportsListResponse } from "./types/reports-list";

export type ReportsBattleKind = "open-field" | "swarming" | "rally" | "garrison";
export type AccountReports = { governorId: number; kind: ReportsBattleKind };

export const seasons = {
  "1": "Season 1",
  "2": "Season 2",
  "3": "Season 3",
  "100": "Season of Conquest",
} as const;

export const arkMatches = {
  "1": "Golden Battleground",
  "6": "Silver Battleground",
  "3": "Osiris League",
  "2": "Practice Match",
  "5": "Custom Match",
} as const;

export function parseReportId(value: string) {
  const id = Number(value);
  return /^\d+$/.test(value) && Number.isSafeInteger(id) && id > 0 ? id : null;
}

const id = createParser({ parse: parseReportId, serialize: String });
const side = parseAsStringLiteral(["sender", "opponent", "both"]);
const filterParsers = {
  playerId: id,
  type: parseAsStringLiteral(["home", "ark", "kvk", "strife"]),
  subtype: parseAsStringLiteral(["1", "2", "3", "5", "6", "100"]),
  primary: id,
  secondary: id,
  senderPrimary: id,
  senderSecondary: id,
  opponentPrimary: id,
  opponentSecondary: id,
  rally: side,
  garrison: side,
  building: parseAsStringLiteral(["flag", "fortress", "other"]),
  openField: parseAsStringLiteral(["1"]),
};

export type ReportFilters = inferParserType<typeof filterParsers>;
export const reportParsers = { ...filterParsers, after: parseAsString, before: parseAsString };

export function rolesOverlap(rally: ReportFilters["rally"], garrison: ReportFilters["garrison"]) {
  return !!rally && !!garrison && (rally === garrison || rally === "both" || garrison === "both");
}

// Normalize deep links and editor changes with the same rules before sending them to the API.
export function normalizeReportFilters(
  filters: ReportFilters,
  account?: AccountReports
): ReportFilters {
  const { type, subtype } = filters;
  const subtypes = type === "kvk" ? seasons : type === "ark" ? arkMatches : null;
  const openField = account ? null : filters.openField;
  const rally = account || openField ? null : filters.rally;
  const garrison =
    account || openField || rolesOverlap(rally, filters.garrison) ? null : filters.garrison;
  return {
    ...filters,
    // Do not mix a new pairing with constraints from an older, side-specific link.
    ...(filters.primary || filters.secondary
      ? {
          senderPrimary: null,
          senderSecondary: null,
          opponentPrimary: null,
          opponentSecondary: null,
        }
      : {}),
    secondary: filters.secondary === filters.primary ? null : filters.secondary,
    playerId: account ? null : filters.playerId,
    subtype: subtypes && subtype && Object.hasOwn(subtypes, subtype) ? subtype : null,
    openField,
    rally,
    garrison,
    building: garrison ? filters.building : null,
  };
}

export const serializeReportLocation = createSerializer(reportParsers, { urlKeys: reportUrlKeys });

const serializeReports = createSerializer(
  { ...reportParsers, receiver: parseAsInteger, kind: parseAsString },
  { urlKeys: reportUrlKeys }
);

export function buildReportsQueryParams(
  filters: ReportFilters,
  before: string | null,
  after: string | null,
  account?: AccountReports
) {
  return serializeReports({
    ...filters,
    before: before || null,
    after: before ? null : after || null,
    receiver: account?.governorId,
    kind: account?.kind,
  });
}

export async function loadReportPage(
  query: string,
  signal: AbortSignal
): Promise<ReportsListResponse> {
  const response = await fetch(`/proxy/v1/reports/battle${query}`, { cache: "no-store", signal });
  if (!response.ok) throw new Error("Failed to fetch reports");
  return response.json();
}
