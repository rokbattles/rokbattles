import {
  createParser,
  createSerializer,
  type inferParserType,
  parseAsInteger,
  parseAsString,
  parseAsStringLiteral,
} from "nuqs";
import { accountArenaEndpoint } from "./olympian-arena-api";
import { reportUrlKeys } from "./report-url-keys";
import type { ReportsListResponse } from "./types/reports-list";

export type ReportsBattleKind = "open-field" | "swarming" | "rally" | "garrison";
export type AccountReports = { governorId: number; kind: ReportsBattleKind };

export type ReportsSource = AccountReports | { kind: "arena"; governorId?: number };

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
  rally: side,
  garrison: side,
  building: parseAsStringLiteral(["flag", "fortress", "other"]),
  openField: parseAsStringLiteral(["1"]),
};

export type ReportFilters = inferParserType<typeof filterParsers>;
const pageParsers = { ...filterParsers, after: parseAsString, before: parseAsString };
// cursorGovernor belongs to personal Arena navigation only. Never forward it to the API.
export const reportParsers = { ...pageParsers, cursorGovernor: parseAsInteger };

export function rolesOverlap(rally: ReportFilters["rally"], garrison: ReportFilters["garrison"]) {
  return !!rally && !!garrison && (rally === garrison || rally === "both" || garrison === "both");
}

// Normalize deep links and editor changes with the same rules before sending them to the API.
export function normalizeReportFilters(
  filters: ReportFilters,
  source?: ReportsSource
): ReportFilters {
  const type = source?.kind === "arena" ? null : filters.type;
  const { subtype } = filters;
  const subtypes = type === "kvk" ? seasons : type === "ark" ? arkMatches : null;
  const allowRoles = source == null;
  const openField = allowRoles ? filters.openField : null;
  const rally = allowRoles && !openField ? filters.rally : null;
  const garrison =
    allowRoles && !openField && !rolesOverlap(rally, filters.garrison) ? filters.garrison : null;
  return {
    ...filters,
    secondary: filters.secondary === filters.primary ? null : filters.secondary,
    playerId: source?.governorId != null ? null : filters.playerId,
    type,
    subtype: subtypes && subtype && Object.hasOwn(subtypes, subtype) ? subtype : null,
    openField,
    rally,
    garrison,
    building: garrison ? filters.building : null,
  };
}

export const serializeReportLocation = createSerializer(reportParsers, { urlKeys: reportUrlKeys });

const serializeReports = createSerializer(
  { ...pageParsers, receiver: parseAsInteger, kind: parseAsString },
  { urlKeys: reportUrlKeys }
);

export function reportPageUrl(
  filters: ReportFilters,
  before: string | null,
  after: string | null,
  source?: ReportsSource
) {
  const arena = source?.kind === "arena";
  const query = serializeReports({
    ...filters,
    before: before || null,
    after: before ? null : after || null,
    receiver: arena ? null : source?.governorId,
    kind: arena ? null : source?.kind,
  });
  if (!arena) return `/proxy/v1/reports/battle${query}`;
  const endpoint =
    source.governorId == null
      ? "/proxy/v1/reports/duelbattle2"
      : accountArenaEndpoint(source.governorId);
  return endpoint + query;
}

export class ReportFilterError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.code = code;
  }
}

export async function loadReportPage<Row>(
  url: string,
  signal: AbortSignal
): Promise<ReportsListResponse<Row>> {
  const response = await fetch(url, { cache: "no-store", signal });
  if (response.status === 400) {
    const body: unknown = await response.json().catch(() => null);
    if (
      body &&
      typeof body === "object" &&
      "code" in body &&
      typeof body.code === "string" &&
      (body.code === "report_filters_conflict" ||
        body.code === "report_filter_requires_receiver" ||
        body.code === "report_subtype_invalid") &&
      "message" in body &&
      typeof body.message === "string" &&
      body.message.trim()
    ) {
      throw new ReportFilterError(body.code, body.message);
    }
  }
  if (!response.ok) throw new Error("Failed to fetch reports");
  return response.json();
}
