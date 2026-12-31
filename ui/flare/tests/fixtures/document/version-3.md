# Sailings

> Read this before the crossing season starts.

Forecasts come from the mid-channel buoy, which reports every ten minutes.

Each vessel has a gust limit in knots, stored as `gust_limit_knots`. A new forecast arrives every hour. If its peak gust for the crossing is above the limit, the sailing is held and passengers see a notice that says the sailing is under review.

## When a sailing is held

- The skipper sees the forecast **and** the limit.
- A held sailing keeps its berth.

| Vessel | Gust limit |
| --- | ---: |
| Curlew | 38 |
| Petrel | 42 |

```rust
fn held(peak: u32, limit: u32) -> bool {
    peak > limit
}
```

```mermaid
flowchart LR
  forecast[Forecast] --> held[Held]
```

Figure 1. What happens to one sailing.

A gust that is more than 8 knots above the limit cancels the sailing at once, with no review.
