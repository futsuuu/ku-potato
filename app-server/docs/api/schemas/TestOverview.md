# TestOverview

**Type:** `object`

Read-only test overview. Does not include test questions or answers.

- **`status` (required)**: `string`, possible values: `"not-started", "in-progress", "completed", "unknown"`
- **`attemptNumber`**: `integer | null`, format: `int32`, minimum: `0`
- **`closesAt`**: `string | null`, format: `date-time`
- **`maximumScore`**: `number | null`, format: `double`
- **`opensAt`**: `string | null`, format: `date-time`
- **`precautions`**: `string | null`
- **`questionCount`**: `integer | null`, format: `int32`, minimum: `0`
- **`remainingAttempts`**: `integer | null`, format: `int32`, minimum: `0`
- **`resultsAvailableAt`**: `string | null`, format: `date-time`
- **`retrievedAt`**: `string | null`, format: `date-time`
- **`submissionDueAt`**: `string | null`, format: `date-time`
- **`timeLimitMinutes`**: `integer | null`, format: `int32`, minimum: `0`

**Example:**

```json
{
  "attemptNumber": null,
  "closesAt": null,
  "maximumScore": null,
  "opensAt": null,
  "precautions": null,
  "questionCount": null,
  "remainingAttempts": null,
  "resultsAvailableAt": null,
  "retrievedAt": null,
  "status": "not-started",
  "submissionDueAt": null,
  "timeLimitMinutes": null
}
```

[API index](../README.md)
