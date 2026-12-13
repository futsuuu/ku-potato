# GoogleDriveFolderEntry

**One of:**

- `object`
  - **`id` (required)**: `string`
  - **`kind` (required)**: `string`, possible values: `"file"`
  - **`name` (required)**: `string`
  - **`observedInLatestRetrieval` (required)**: `boolean`
  - **`url` (required)**: `string`
  - **`savedFile`**: [SavedFile](SavedFile.md) | `null`
- `object`, maxProperties: `5`
  - **`id` (required)**: `string`
  - **`kind` (required)**: `string`, possible values: `"folder"`
  - **`name` (required)**: `string`
  - **`observedInLatestRetrieval` (required)**: `boolean`
  - **`url` (required)**: `string`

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
