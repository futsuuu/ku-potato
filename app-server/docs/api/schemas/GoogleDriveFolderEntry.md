# GoogleDriveFolderEntry

**One of:**

- `object`
  - **`id` (required)**: `string`, minLength: `1`, maxLength: `256`, pattern: `^[A-Za-z0-9_-]+$`
  - **`kind` (required)**: `string`, possible values: `"file"`
  - **`name` (required)**: `string`
  - **`observedInLatestRetrieval` (required)**: `boolean`
  - **`url` (required)**: `string`, format: `uri`
  - **`savedFile`**: [SavedFile](SavedFile.md) | `null`
- `object`, maxProperties: `5`
  - **`id` (required)**: `string`, minLength: `1`, maxLength: `256`, pattern: `^[A-Za-z0-9_-]+$`
  - **`kind` (required)**: `string`, possible values: `"folder"`
  - **`name` (required)**: `string`
  - **`observedInLatestRetrieval` (required)**: `boolean`
  - **`url` (required)**: `string`, format: `uri`

**Example:**

```json
{
  "id": "file_123",
  "kind": "file",
  "name": "Handout.pdf",
  "observedInLatestRetrieval": false,
  "url": "https://drive.google.com/file/d/file_123/view?resourcekey=key"
}
```

[API index](../README.md)
