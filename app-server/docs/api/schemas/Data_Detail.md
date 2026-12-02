# Data\_Detail

**Type:** `object`

- **`data` (required)**: `object`
  - **`course` (required)**: [Course](Course.md)
  - **`material` (required)**: [Material](Material.md)
  - **`resources` (required)**: array of [Resource](Resource.md)
  - **`questionnaire`**: [Questionnaire](Questionnaire.md) | `null`

    Read-only questionnaire details. Questions and choices are ordered as displayed by the LMS. Does not include submitted or draft answers.
  - **`report`**: [Report](Report.md) | `null`
  - **`testOverview`**: [TestOverview](TestOverview.md) | `null`

    Read-only test overview. Does not include test questions or answers.

**Example:**

```json
{
  "data": {
    "course": {},
    "material": {},
    "questionnaire": {},
    "report": {},
    "resources": [
      {}
    ],
    "testOverview": {}
  }
}
```

[API index](../README.md)
