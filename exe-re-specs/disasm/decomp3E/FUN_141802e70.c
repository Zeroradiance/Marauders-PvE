
void FUN_141802e70(undefined8 param_1,undefined8 param_2)

{
  undefined8 uVar1;
  undefined8 *puVar2;
  undefined1 local_res18 [16];
  undefined8 local_38;
  uint local_30;
  longlong local_28 [2];
  
  FUN_142f41270();
  local_38 = 2;
  local_30 = local_30 & 0xffffff00;
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"Inventory",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"MYTurret",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"IsFlyingShip",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  local_38 = 2;
  local_30 = local_30 & 0xffffff00;
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"bHealing",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  FUN_1434e76a0(uVar1,param_2,&local_38);
  local_38 = 2;
  local_30 = local_30 & 0xffffff00;
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"bOnSpeed",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  FUN_1434e76a0(uVar1,param_2,&local_38);
  local_38 = 3;
  local_30 = local_30 & 0xffffff00;
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"bIsTargeting",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  FUN_1434e76a0(uVar1,param_2,&local_38);
  local_38 = 3;
  local_30 = local_30 & 0xffffff00;
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"bWantsToRun",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"bIsWeaponObstructed",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"ObstructionDistance",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  local_38 = 3;
  local_30 = local_30 & 0xffffff00;
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"Lean",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"CurrentWeapon",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"Health",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"bIsStunned",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"bIsVaulting",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"bVaultForward",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"CurrentVaultMarker",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"bIsAIControlled",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"bIsAiming",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"DoRep_HeadMesh",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"R_HeadMesh",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"DoRep_ChestMesh",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"R_ChestMesh",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"DoRep_BagMesh",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"R_BagMesh",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  local_38 = 0;
  local_30 = 0;
  FUN_1434e76a0(uVar1,param_2,&local_38);
  local_38 = 3;
  local_30 = local_30 & 0xffffff00;
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"HelmControlUsing",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  FUN_1434e76a0(uVar1,param_2,&local_38);
  local_38 = 3;
  local_30 = local_30 & 0xffffff00;
  uVar1 = FUN_1418d2230();
  FUN_1418d2230();
  puVar2 = (undefined8 *)FUN_141a554d0(local_res18,L"TurretControlUsing",1);
  FUN_141a631e0(puVar2,local_28);
  if (local_28[0] != 0) {
    FUN_141962110();
  }
  uVar1 = FUN_1407f3250(uVar1,*puVar2);
  FUN_1434e76a0(uVar1,param_2,&local_38);
  return;
}


