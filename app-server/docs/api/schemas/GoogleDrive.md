# GoogleDrive

**One of:**

- `object`
  - **`id` (required)**: `string`, minLength: `1`, maxLength: `256`, pattern: `^[A-Za-z0-9_-]+$`
  - **`kind` (required)**: `string`, possible values: `"file"`
  - **`savedFile`**: [SavedFile](SavedFile.md) | `null`
- `object`, maxProperties: `2`
  - **`id` (required)**: `string`, minLength: `1`, maxLength: `256`, pattern: `^[A-Za-z0-9_-]+$`
  - **`kind` (required)**: `string`, possible values: `"folder"`

**Example:**

```json
{
  "id": "drive_file-123",
  "kind": "file"
}
```

[API index](../README.md)
