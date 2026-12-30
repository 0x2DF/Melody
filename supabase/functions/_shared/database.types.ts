
export type Json = string | number | boolean | null | { [key: string]: Json | undefined } | Json[]

export type Database = {
  
  "public": {
          Tables: {
            "discoveries": {
                  Row: {
                    "added_via": string,"album": string | null,"artist": string,"created_at": string,"deleted_at": string | null,"favorite": boolean,"genre": string | null,"id": string,"note": string | null,"reference_url": string | null,"status": string,"title": string,"track_key": string | null,"updated_at": string,"user_id": string,"video_id": string | null
                  }
                  ComputedFields: never
                  Insert: {
                    "added_via"?: string,"album"?: string | null,"artist"?: string,"created_at"?: string,"deleted_at"?: string | null,"favorite"?: boolean,"genre"?: string | null,"id": string,"note"?: string | null,"reference_url"?: string | null,"status"?: string,"title"?: string,"track_key"?: string | null,"updated_at"?: string,"user_id"?: string,"video_id"?: string | null
                  }
                  Update: {
                    "added_via"?: string,"album"?: string | null,"artist"?: string,"created_at"?: string,"deleted_at"?: string | null,"favorite"?: boolean,"genre"?: string | null,"id"?: string,"note"?: string | null,"reference_url"?: string | null,"status"?: string,"title"?: string,"track_key"?: string | null,"updated_at"?: string,"user_id"?: string,"video_id"?: string | null
                  }
                  Relationships: [
                    
                  ]
                },"feature_gates": {
                  Row: {
                    "description": string | null,"feature": string,"min_tier": string
                  }
                  ComputedFields: never
                  Insert: {
                    "description"?: string | null,"feature": string,"min_tier": string
                  }
                  Update: {
                    "description"?: string | null,"feature"?: string,"min_tier"?: string
                  }
                  Relationships: [
                    
                  ]
                },"jam_sessions": {
                  Row: {
                    "cert_fingerprint": string,"created_at": string,"ended_at": string | null,"expires_at": string,"host_id": string,"id": string,"join_code": string,"lan_endpoints": NonNullable<Json>,"status": string
                  }
                  ComputedFields: never
                  Insert: {
                    "cert_fingerprint": string,"created_at"?: string,"ended_at"?: string | null,"expires_at"?: string,"host_id": string,"id"?: string,"join_code": string,"lan_endpoints": NonNullable<Json>,"status"?: string
                  }
                  Update: {
                    "cert_fingerprint"?: string,"created_at"?: string,"ended_at"?: string | null,"expires_at"?: string,"host_id"?: string,"id"?: string,"join_code"?: string,"lan_endpoints"?: NonNullable<Json>,"status"?: string
                  }
                  Relationships: [
                    {
      foreignKeyName: "jam_sessions_host_id_fkey"
      columns: ["host_id"]
isOneToOne: false
      referencedRelation: "profiles"
      referencedColumns: ["id"]
    }
                  ]
                },"preset_sources": {
                  Row: {
                    "config": NonNullable<Json>,"enabled": boolean,"id": string,"kind": string,"name": string,"sort": number
                  }
                  ComputedFields: never
                  Insert: {
                    "config": NonNullable<Json>,"enabled"?: boolean,"id"?: string,"kind": string,"name": string,"sort"?: number
                  }
                  Update: {
                    "config"?: NonNullable<Json>,"enabled"?: boolean,"id"?: string,"kind"?: string,"name"?: string,"sort"?: number
                  }
                  Relationships: [
                    
                  ]
                },"profiles": {
                  Row: {
                    "avatar_url": string | null,"created_at": string,"display_name": string | null,"id": string,"tier": Database["public"]['Enums']["tier"],"updated_at": string
                  }
                  ComputedFields: never
                  Insert: {
                    "avatar_url"?: string | null,"created_at"?: string,"display_name"?: string | null,"id": string,"tier"?: Database["public"]['Enums']["tier"],"updated_at"?: string
                  }
                  Update: {
                    "avatar_url"?: string | null,"created_at"?: string,"display_name"?: string | null,"id"?: string,"tier"?: Database["public"]['Enums']["tier"],"updated_at"?: string
                  }
                  Relationships: [
                    
                  ]
                },"rate_limits": {
                  Row: {
                    "count": number,"user_id": string,"window_start": string
                  }
                  ComputedFields: never
                  Insert: {
                    "count": number,"user_id": string,"window_start": string
                  }
                  Update: {
                    "count"?: number,"user_id"?: string,"window_start"?: string
                  }
                  Relationships: [
                    
                  ]
                }
          }
          Views: {
            [_ in never]: never
          }
          Functions: {
            "custom_access_token_hook":
{ Args: { "event": Json }; Returns: Json
                           },
"may_use_discoveries":
{ Args: Record<PropertyKey, never>; Returns: boolean
                           },
"tier_rank":
{ Args: { "t": string }; Returns: number
                           }
          }
          Enums: {
            "tier": "registered"|"premium"
          }
          CompositeTypes: {
            [_ in never]: never
          }
        }
}

type DatabaseWithoutInternals = Omit<Database, '__InternalSupabase'>

type DefaultSchema = DatabaseWithoutInternals[Extract<keyof Database, "public">]

export type Tables<
  DefaultSchemaTableNameOrOptions extends
    | keyof (DefaultSchema["Tables"] & DefaultSchema["Views"])
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
        DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
      DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])[TableName] extends {
      Row: infer R
    }
    ? R
    : never
  : DefaultSchemaTableNameOrOptions extends keyof (DefaultSchema["Tables"] & DefaultSchema["Views"])
  ? (DefaultSchema["Tables"] & DefaultSchema["Views"])[DefaultSchemaTableNameOrOptions] extends {
      Row: infer R
    }
    ? R
    : never
  : never

export type TablesInsert<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Insert: infer I
    }
    ? I
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
  ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
      Insert: infer I
    }
    ? I
    : never
  : never

export type TablesUpdate<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Update: infer U
    }
    ? U
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
  ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
      Update: infer U
    }
    ? U
    : never
  : never

export type Enums<
  DefaultSchemaEnumNameOrOptions extends
    | keyof DefaultSchema["Enums"]
    | { schema: keyof DatabaseWithoutInternals },
  EnumName extends DefaultSchemaEnumNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"]
    : never = never
> = DefaultSchemaEnumNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"][EnumName]
  : DefaultSchemaEnumNameOrOptions extends keyof DefaultSchema["Enums"]
  ? DefaultSchema["Enums"][DefaultSchemaEnumNameOrOptions]
  : never

export type CompositeTypes<
  PublicCompositeTypeNameOrOptions extends
    | keyof DefaultSchema["CompositeTypes"]
    | { schema: keyof DatabaseWithoutInternals },
  CompositeTypeName extends PublicCompositeTypeNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"]
    : never = never
> = PublicCompositeTypeNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"][CompositeTypeName]
  : PublicCompositeTypeNameOrOptions extends keyof DefaultSchema["CompositeTypes"]
  ? DefaultSchema["CompositeTypes"][PublicCompositeTypeNameOrOptions]
  : never

export const Constants = {
  "public": {
          Enums: {
            "tier": ["registered", "premium"]
          }
        }
} as const
