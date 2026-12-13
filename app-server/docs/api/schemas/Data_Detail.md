# Data\_Detail

**Type:** `object`

- **`data` (required)**: `object`

  contentArchived is true when the included report, test overview, or questionnaire is saved history because the material is archived or its detail link is unavailable. It is false if none is included. Individual resources carry their own archived flags.
  - **`contentArchived` (required)**: `boolean`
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
    "contentArchived": true,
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
