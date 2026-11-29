# Data\_GoogleDriveFolderContents

**Type:** `object`

- **`data` (required)**: `object`

  Observed direct children, without recursive listing or file download. Completeness is unknown. Entries are sorted by last observed name, then ID; Google Drive folders have no intrinsic entry order. observedInLatestRetrieval=false means unobserved, not deleted or inaccessible.
  - **`completeness` (required)**: `string`, possible values: `"unknown"`
  - **`entries` (required)**: array of [GoogleDriveFolderEntry](GoogleDriveFolderEntry.md)
  - **`folderId` (required)**: `string`, minLength: `1`, maxLength: `256`, pattern: `^[A-Za-z0-9_-]+$`
  - **`retrievedAt` (required)**: `string`, format: `date-time`

**Example:**

```json
{
  "data": {
    "completeness": "unknown",
    "entries": [
      {
        "id": "child",
        "kind": "folder",
        "name": "Child folder",
        "observedInLatestRetrieval": true,
        "url": "https://drive.google.com/drive/folders/child?resourcekey=key"
      }
    ],
    "folderId": "root",
    "retrievedAt": "2026-04-01T00:00:00Z"
  }
}
```

[API index](../README.md)
