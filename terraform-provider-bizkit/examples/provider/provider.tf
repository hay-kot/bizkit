terraform {
  required_providers {
    bizkit = {
      source = "hay-kot/bizkit"
    }
  }
}

# Or set BIZKIT_ENDPOINT, BIZKIT_TOKEN and BIZKIT_WORKSPACE_ID.
provider "bizkit" {
  endpoint     = "https://bizkit.example.com"
  token        = var.bizkit_token
  workspace_id = "01a20560-0a68-7703-8e0c-5c2b8d9e8f01"
}

variable "bizkit_token" {
  type      = string
  sensitive = true
}
