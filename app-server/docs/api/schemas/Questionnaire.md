# Questionnaire

Read-only questionnaire details. Questions and choices are ordered as displayed by the LMS. Does not include submitted or draft answers.

**All of:**

- [Correction](Correction.md)
- `object`
  - **`questions` (required)**: array of [QuestionnaireQuestion](QuestionnaireQuestion.md)
  - **`status` (required)**: `string`, possible values: `"unanswered", "answered", "unknown"`
  - **`anonymous`**: `boolean | null`
  - **`closesAt`**: `string | null`, format: `date-time`
  - **`opensAt`**: `string | null`, format: `date-time`
  - **`resultsAvailableAt`**: `string | null`, format: `date-time`
  - **`retrievedAt`**: `string | null`, format: `date-time`

[API index](../README.md)
