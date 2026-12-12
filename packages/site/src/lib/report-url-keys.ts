// Used at first paint as well as by the report list. Keep this independent of React and nuqs.
export const reportUrlKeys = {
  type: "type",
  subtype: "subtype",
  before: "before",
  after: "after",
  playerId: "pid",
  primary: "pc",
  secondary: "sc",
  rally: "rs",
  garrison: "gs",
  building: "gb",
  openField: "of",
} as const;
