# GoogleDrive

**One of:**

- `object`
  - **`id` (required)**: `string`
  - **`kind` (required)**: `string`, possible values: `"file"`
  - **`savedFile`**: [SavedFile](SavedFile.md) | `null`
- `object`, maxProperties: `2`
  - **`id` (required)**: `string`
  - **`kind` (required)**: `string`, possible values: `"folder"`

**Example:**

```json
{
  "id": "drive_file-123",
  "kind": "file"
}
```

[API index](../README.md)
