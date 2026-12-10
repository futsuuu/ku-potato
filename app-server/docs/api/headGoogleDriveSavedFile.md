# Read saved Google Drive file headers

- **Method:** `HEAD`
- **Path:** `/google-drive/files/{fileId}/file`
- **Operation ID:** `headGoogleDriveSavedFile`

Returns headers for the complete saved Google Drive file without a response body. Ignores Range, If-Range, If-Modified-Since, and If-Unmodified-Since.

## Effective servers

- `/`

## Path parameters

- **`fileId` (required)**: `string`, minLength: `1`, maxLength: `256`, pattern: `^[A-Za-z0-9_-]+$`

## Header parameters

- **`If-None-Match`**: `string | null`
- **`If-Match`**: `string | null`

## Responses

### 200

### 304

### 400

### 403

### 404

### 412 A request precondition failed.

### 500

[API index](README.md)
