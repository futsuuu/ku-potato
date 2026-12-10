# Read saved file headers

- **Method:** `HEAD`
- **Path:** `/materials/{materialId}/resources/{resourceId}/file`
- **Operation ID:** `headSavedFile`

Returns headers for the complete saved file without a response body. Ignores Range, If-Range, If-Modified-Since, and If-Unmodified-Since.

## Effective servers

- `/`

## Path parameters

- **`materialId` (required)**: `string`, maxLength: `200`, pattern: `^[A-Z]+[0-9]+$`
- **`resourceId` (required)**: `string`, maxLength: `200`, pattern: `^SRS[0-9]+$`

## Header parameters

- **`If-None-Match`**: `string | null`

  Return 304 if the saved file's ETag matches.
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
