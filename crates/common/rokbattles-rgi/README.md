# Rally/Garrison Intelligence

RGI-1 analyzes the reporting side of a completed rally or garrison battle. The API
uses the battle start time to select eligible Season of Conquest KvK reports from
December 1, 2026 UTC onward. It needs troop samples and direct contact between
the rally and the structure.

## Enabling analysis

Set `RGI_MODEL_PATH` to a local RGI-1 bundle readable by the API process.
The API loads it once at startup. Restart the API after replacing the file.
If the setting is blank or the bundle cannot be loaded, reports still work
and the API omits the `rgi` field. The repository contains no model weights.

## Reading the report

- **Combat performance** compares recorded changes in troop count with the model's estimates.
- **Reinforcement coverage** compares arrivals with the estimated rate needed to maintain strength. At 100%, the two rates match.
- **Critical strength risk** estimates the chance of reaching 25% of opening strength or less within the next 60 seconds. A battle can continue below that threshold.

![RGI-1 reinforcement coverage shown with synthetic data](report.png)
