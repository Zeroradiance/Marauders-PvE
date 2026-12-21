
void FUN_140b30420(longlong *param_1,longlong param_2)

{
  char cVar1;
  longlong local_18 [2];
  
  local_18[0] = 0;
  local_18[1] = 0;
  FUN_141c2a250();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,local_18);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),local_18);
  }
  *(ulonglong *)(param_2 + 0x20) =
       (ulonglong)(*(longlong *)(param_2 + 0x20) != 0) + *(longlong *)(param_2 + 0x20);
  cVar1 = (**(code **)(*param_1 + 0xdd8))(param_1,local_18);
  if (cVar1 == '\0') {
    FUN_141ae7e20(L"ServerAcceptPlayer_Validate");
  }
  else {
    (**(code **)(*param_1 + 0xde0))(param_1,local_18);
  }
  if (local_18[0] != 0) {
    FUN_141962110();
  }
  return;
}


