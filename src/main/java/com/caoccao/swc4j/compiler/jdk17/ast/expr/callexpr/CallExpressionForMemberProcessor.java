/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.expr.callexpr;

import com.caoccao.swc4j.ast.clazz.Swc4jAstComputedPropName;
import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateName;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstAssignExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstClassExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstNewExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstOptChainExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstSuperPropExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTaggedTpl;
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstUpdateExpr;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstMemberProp;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamInstantiation;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LineNumberUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralTypeUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.StringApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;

/**
 * Generates the calls of members: the methods of classes, the JavaScript methods of arrays, lists and strings, and
 * the functions in fields. The same decision serves the generation and the type inference.
 */
public final class CallExpressionForMemberProcessor {
    private final CallExpressionForArrayListProcessor arrayListProcessor;
    private final CallExpressionForArrayProcessor arrayProcessor;
    private final ByteCodeCompiler compiler;
    private final CallExpressionForFunctionalInterfaceProcessor functionalInterfaceProcessor;
    private final CallExpressionForStringProcessor stringProcessor;

    /**
     * Constructs a new CallExpressionForMemberProcessor.
     *
     * @param compiler                     the bytecode compiler instance
     * @param functionalInterfaceProcessor the processor that calls functions
     */
    public CallExpressionForMemberProcessor(
            ByteCodeCompiler compiler, CallExpressionForFunctionalInterfaceProcessor functionalInterfaceProcessor) {
        this.compiler = compiler;
        this.functionalInterfaceProcessor = functionalInterfaceProcessor;
        arrayListProcessor = new CallExpressionForArrayListProcessor(compiler);
        arrayProcessor = new CallExpressionForArrayProcessor(compiler);
        stringProcessor = new CallExpressionForStringProcessor(compiler);
    }

    /**
     * Get the index of the first literal whose evaluation has to stay in order with the arguments after it.
     *
     * @return the index, which is the number of the arguments if there is no such literal
     */
    private static int getDependentLiteralIndex(List<Swc4jAstExprOrSpread> args) {
        for (int i = 0; i < args.size(); i++) {
            ISwc4jAstExpr expr = AstUtils.stripParentheses(args.get(i).getExpr());
            boolean isLiteral = expr instanceof Swc4jAstArrayLit || expr instanceof Swc4jAstObjectLit;
            if (isLiteral && !isConstant(expr) && args.subList(i + 1, args.size()).stream()
                    .anyMatch(arg -> !isConstant(AstUtils.stripParentheses(arg.getExpr())))) {
                return i;
            }
        }
        return args.size();
    }

    /**
     * Does an expression have the same value whenever it is evaluated, or does its evaluation run no code of the program.
     */
    private static boolean isConstant(ISwc4jAst ast) {
        return ast instanceof Swc4jAstArrowExpr || ast instanceof Swc4jAstFnExpr
                || !(ast instanceof Swc4jAstIdent || ast instanceof Swc4jAstMemberExpr || ast instanceof Swc4jAstThisExpr
                || ast instanceof Swc4jAstCallExpr || ast instanceof Swc4jAstNewExpr || ast instanceof Swc4jAstOptChainExpr
                || ast instanceof Swc4jAstAssignExpr || ast instanceof Swc4jAstUpdateExpr
                || ast instanceof Swc4jAstTaggedTpl || ast instanceof Swc4jAstSuperPropExpr
                || ast instanceof Swc4jAstClassExpr)
                && ast.getChildNodes().stream().allMatch(CallExpressionForMemberProcessor::isConstant);
    }

    /**
     * Find the method that a call runs.
     *
     * @param ast        the call
     * @param memberExpr the member
     * @param args       the arguments
     * @return the method or null if the member is a function value or a method of JavaScript
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public MemberResolver.ResolvedMethod findMethod(
            ISwc4jAst ast, Swc4jAstMemberExpr memberExpr, List<Swc4jAstExprOrSpread> args)
            throws Swc4jByteCodeCompilerException {
        return resolve(ast, memberExpr, args).method;
    }

    /**
     * Generate the call of a member.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the call
     * @param memberExpr  the member
     * @param args        the arguments
     * @param typeArgs    the type arguments
     * @param returnTypeInfo the wanted type or null
     * @param hasReceiver true if the receiver is already on the stack
     * @param missingMethod branches to the null result when an optional method is absent, or null for a required call
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            Swc4jAstMemberExpr memberExpr,
            List<Swc4jAstExprOrSpread> args,
            Optional<Swc4jAstTsTypeParamInstantiation> typeArgs,
            ReturnTypeInfo returnTypeInfo,
            boolean hasReceiver, List<Integer> missingMethod) throws Swc4jByteCodeCompilerException {
        MemberCall call = resolve(ast, memberExpr, args);
        if (!call.alternatives.isEmpty()) {
            if (!hasReceiver) {
                compiler.getExpressionProcessor().generateValue(
                        code, classWriter, memberExpr.getObj(), call.valueType);
            }
            generateAlternatives(code, classWriter, ast, memberExpr, args, typeArgs, call);
            return;
        }
        if (call.method != null && call.method.methodInfo().isStatic()) {
            CallUtils.generateCall(compiler, code, classWriter, ast, call.args, call.method,
                    CallUtils.getTypeArguments(compiler, null, call.method, typeArgs, call.args));
            return;
        }
        if (call.location != null && !hasReceiver) {
            // The receiver of the member is a part of the location
            call.location.generateValue(code, classWriter);
        } else if (!hasReceiver) {
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, memberExpr.getObj(), call.valueType);
        } else if (call.location != null) {
            call.location.generateKey(code, classWriter);
            call.location.generateLoad(code, classWriter);
        }
        generateResolved(code, classWriter, ast, memberExpr, args, typeArgs, returnTypeInfo, call, missingMethod);
    }

    /**
     * Find the type of the union that an object has if one of them is an interface, which the class of the object does not
     * have to declare.
     *
     * @return the slot of the index of the type, or -1 if each type is a class
     */
    private int generateAlternativeIndex(CodeBuilder code, ClassWriter classWriter, int receiverSlot, MemberCall call) {
        List<String> types = call.alternatives.stream().map(alternative -> alternative.receiver.type()).toList();
        if (types.stream().noneMatch(type -> compiler.getObjectLiteralProcessor().isInstanceType(type))) {
            return -1;
        }
        var cp = classWriter.getConstantPool();
        code.aload(receiverSlot);
        CodeGeneratorUtils.loadInt(code, classWriter, types.size());
        CodeGeneratorUtils.newArray(code, classWriter, "Ljava/lang/Class;");
        for (int i = 0; i < types.size(); i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            code.ldc(cp.addClass(TypeConversionUtils.toInternalName(types.get(i))));
            code.aastore();
        }
        code.invokestatic(cp.addMethodRef("com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils",
                "getTypeIndex", "(Ljava/lang/Object;[Ljava/lang/Class;)I"));
        int indexSlot = compiler.getMemory().getCompilationContext().getLocalVariableTable()
                .allocateTemporary(ConstantJavaType.ABBR_INTEGER);
        code.istore(indexSlot);
        return indexSlot;
    }

    /**
     * Generate the call of a method that several types of a union have. The type of the receiver on the stack selects the
     * method, and the arguments are only evaluated once and from left to right.
     */
    private void generateAlternatives(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            Swc4jAstMemberExpr memberExpr,
            List<Swc4jAstExprOrSpread> args,
            Optional<Swc4jAstTsTypeParamInstantiation> typeArgs,
            MemberCall call) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable =
                compiler.getMemory().getCompilationContext().getLocalVariableTable();
        String returnType = inferElementType(ast, memberExpr, args, typeArgs, call).type();
        int depth = code.getStackDepth() - 1;
        int receiverSlot = localVariableTable.allocateTemporary(call.valueType);
        code.astore(receiverSlot);
        localVariableTable.enterScope();
        try {
            // The arguments are evaluated in their order. A literal gets its type from each call, so it and the arguments
            // after it are evaluated there if this is a difference.
            int literalIndex = getDependentLiteralIndex(args);
            List<Swc4jAstExprOrSpread> evaluatedArgs = new ArrayList<>();
            for (int i = 0; i < args.size(); i++) {
                evaluatedArgs.add(i < literalIndex ? generateArgumentVariable(code, classWriter, args.get(i)) : args.get(i));
            }
            int indexSlot = generateAlternativeIndex(code, classWriter, receiverSlot, call);
            List<Integer> endBranches = new ArrayList<>();
            for (int i = 0; i < call.alternatives.size(); i++) {
                GenericTypeInfo.ElementType type = call.alternatives.get(i).receiver;
                List<Integer> nextBranches = List.of();
                if (i < call.alternatives.size() - 1 && indexSlot >= 0) {
                    code.iload(indexSlot);
                    CodeGeneratorUtils.loadInt(code, classWriter, i);
                    nextBranches = List.of(code.getCurrentOffset());
                    code.if_icmpne(0);
                } else if (i < call.alternatives.size() - 1) {
                    code.aload(receiverSlot);
                    code.instanceof_(classWriter.getConstantPool().addClass(
                            TypeConversionUtils.toInternalName(type.type())));
                    nextBranches = List.of(code.getCurrentOffset());
                    code.ifeq(0);
                }
                code.aload(receiverSlot);
                ValueConversionUtils.convert(compiler, code, classWriter, ast, call.valueType, type.type());
                MemberCall alternative = resolve(ast, memberExpr, evaluatedArgs, type);
                if (alternative.location != null) {
                    alternative.location.generateKey(code, classWriter);
                    alternative.location.generateLoad(code, classWriter);
                }
                generateResolved(code, classWriter, ast, memberExpr, evaluatedArgs, typeArgs, null, alternative, null);
                String resultType = inferElementType(ast, memberExpr, evaluatedArgs, typeArgs, alternative).type();
                if (ConstantJavaType.ABBR_VOID.equals(returnType)) {
                    code.discardTo(depth);
                } else if (ConstantJavaType.ABBR_VOID.equals(resultType)) {
                    code.aconst_null();
                } else {
                    ValueConversionUtils.convert(compiler, code, classWriter, ast, resultType, returnType);
                }
                if (i < call.alternatives.size() - 1) {
                    endBranches.addAll(CodeGeneratorUtils.generateGoto(code));
                }
                CodeGeneratorUtils.patchBranches(code, nextBranches);
            }
            CodeGeneratorUtils.patchBranches(code, endBranches);
        } finally {
            localVariableTable.exitScope();
        }
    }

    /**
     * Store the value of an argument in a variable, so that several calls can use it. A literal and a function get their
     * type from each call.
     */
    private Swc4jAstExprOrSpread generateArgumentVariable(
            CodeBuilder code, ClassWriter classWriter, Swc4jAstExprOrSpread arg) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = arg.getExpr();
        GenericTypeInfo.ElementType type = LiteralUtils.isContextual(expr) || LiteralUtils.getConstant(expr) != null
                || compiler.getFunctionTypeResolver().findReference(expr) != null
                ? null : compiler.getTypeResolver().inferElementType(expr);
        if (type == null || type.type() == null) {
            return arg;
        }
        compiler.getExpressionProcessor().generateValue(code, classWriter, expr, type.type(), type.genericTypeInfo());
        LocalVariableTable localVariableTable =
                compiler.getMemory().getCompilationContext().getLocalVariableTable();
        // No identifier of the program contains a space
        String name = "argument " + localVariableTable.getMaxLocals();
        LocalVariable localVariable = localVariableTable.declareVariable(
                Swc4jAstBindingIdent.create(Swc4jAstIdent.create(name)), name, type.type(), false, false,
                new LocalVariable.Details(type.genericTypeInfo(), null, null));
        CodeGeneratorUtils.storeVariable(code, localVariable.index(), type.type());
        return Swc4jAstExprOrSpread.create(Swc4jAstIdent.create(name));
    }

    /**
     * Generate the call of a member whose receiver or whose function is on the stack.
     */
    private void generateResolved(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            Swc4jAstMemberExpr memberExpr,
            List<Swc4jAstExprOrSpread> args,
            Optional<Swc4jAstTsTypeParamInstantiation> typeArgs,
            ReturnTypeInfo returnTypeInfo,
            MemberCall call, List<Integer> missingMethod) throws Swc4jByteCodeCompilerException {
        if (call.location != null) {
            functionalInterfaceProcessor.generateCall(code, classWriter, ast, functionalInterfaceProcessor
                    .resolveTypeArguments(call.location.getElementType(), typeArgs, args), args);
        } else if (call.isText) {
            StringApiUtils.convertToString(code, classWriter, call.receiver.type());
        } else if (call.method != null) {
            ValueConversionUtils.generateCast(compiler, code, classWriter, ast, call.valueType, call.receiver.type());
            var cp = classWriter.getConstantPool();
            if (call.method.isInterface() && !call.method.methodInfo().isObjectMethod()
                    && compiler.getObjectLiteralProcessor().isInstanceType(call.receiver.type())) {
                int receiverClass = cp.addClass(TypeConversionUtils.descriptorToInternalName(call.receiver.type()));
                code.ldc(cp.addString(call.methodName));
                code.ldc(receiverClass);
                code.invokestatic(cp.addMethodRef("com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils",
                        missingMethod == null ? "prepareMember" : "prepareOptionalMember",
                        "(Ljava/lang/Object;Ljava/lang/String;Ljava/lang/Class;)Ljava/lang/Object;"));
                code.checkcast(receiverClass);
                if (missingMethod != null) {
                    code.dup();
                    missingMethod.add(code.getCurrentOffset());
                    code.ifnull(0);
                }
            } else if (!args.isEmpty()) {
                code.dup();
                code.invokestatic(cp.addMethodRef("java/util/Objects", "requireNonNull", "(Ljava/lang/Object;)Ljava/lang/Object;"));
                code.pop();
            }
            Map<Object, GenericTypeInfo.ElementType> typeArguments =
                    CallUtils.getTypeArguments(compiler, call.receiver, call.method, typeArgs, call.args);
            CallUtils.generateCall(compiler, code, classWriter, ast, call.args, call.method, typeArguments);
            // A method that returns this keeps the type of the receiver
            ValueConversionUtils.generateCast(compiler, code, classWriter, ast,
                    CallUtils.getReturnType(call.method, typeArguments).type(), getReturnType(call, typeArguments).type());
        } else {
            if (ValueConversionUtils.getEnumValueType(compiler, call.valueType) != null) {
                ValueConversionUtils.convert(
                        compiler, code, classWriter, ast, call.valueType, call.receiver.type());
            } else {
                ValueConversionUtils.generateCast(compiler, code, classWriter, ast, call.valueType, call.receiver.type());
            }
            LineNumberUtils.setLineNumber(compiler, code, ast);
            BaseApiCallProcessor.ApiCall apiCall = new BaseApiCallProcessor.ApiCall(
                    ast, memberExpr.getObj(), call.receiver, call.methodName, args,
                    returnTypeInfo == null ? null : returnTypeInfo.genericTypeInfo(),
                    compiler.getTypeResolver().toTypeArguments(typeArgs));
            call.apiProcessor.generateCall(code, classWriter, apiCall);
            GenericTypeInfo.ElementType elementType = call.apiProcessor.getReturnedElementType(apiCall);
            if (elementType != null) {
                ValueConversionUtils.convertElement(compiler, code, classWriter, ast, elementType.getBoxedType());
            }
        }
    }

    private BaseApiCallProcessor getApiProcessor(String receiverType) {
        if (TypeConversionUtils.isArrayDescriptor(receiverType)) {
            return arrayProcessor;
        }
        return switch (receiverType) {
            case ConstantJavaType.LJAVA_UTIL_ARRAYLIST, ConstantJavaType.LJAVA_UTIL_LIST,
                 ConstantJavaType.LCOM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_TEMPLATE_STRINGS_ARRAY -> arrayListProcessor;
            case ConstantJavaType.LJAVA_LANG_STRING -> stringProcessor;
            default -> null;
        };
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get the location if its value can be called.
     */
    private ValueLocation getFunctionLocation(ValueLocation location) {
        return location != null && functionalInterfaceProcessor.getReturnType(location.getType()) != null
                ? location : null;
    }

    private GenericTypeInfo.ElementType getReturnType(
            MemberCall call, Map<Object, GenericTypeInfo.ElementType> typeArguments) {
        MethodInfo methodInfo = call.method.methodInfo();
        if (methodInfo.signature().isReturningThis() && !methodInfo.isStatic()
                && ClassHierarchyUtils.isAssignable(compiler, call.receiver.type(), methodInfo.returnType())) {
            return call.receiver;
        }
        GenericTypeInfo.ElementType type = CallUtils.getReturnType(call.method, typeArguments);
        JavaTypeInfo typeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(call.method.owner());
        boolean isJavaCollection = (typeInfo == null || !typeInfo.isDeclaredInTypeScript())
                && ClassHierarchyUtils.isAssignable(compiler, type.type(), "Ljava/lang/Iterable;");
        // The collections of Java have the methods of Java
        return isJavaCollection && type.genericTypeInfo() == null
                ? type.withTypeInfo(GenericTypeInfo.ofClass(List.of())) : type;
    }

    /**
     * Infer the type of the call of a member.
     *
     * @param ast        the call
     * @param memberExpr the member
     * @param args       the arguments
     * @param typeArgs   the type arguments
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(
            ISwc4jAst ast,
            Swc4jAstMemberExpr memberExpr,
            List<Swc4jAstExprOrSpread> args,
            Optional<Swc4jAstTsTypeParamInstantiation> typeArgs) throws Swc4jByteCodeCompilerException {
        return inferElementType(ast, memberExpr, args, typeArgs, resolve(ast, memberExpr, args));
    }

    private GenericTypeInfo.ElementType inferElementType(
            ISwc4jAst ast,
            Swc4jAstMemberExpr memberExpr,
            List<Swc4jAstExprOrSpread> args,
            Optional<Swc4jAstTsTypeParamInstantiation> typeArgs,
            MemberCall call) throws Swc4jByteCodeCompilerException {
        if (!call.alternatives.isEmpty()) {
            GenericTypeInfo.ElementType commonType = null;
            for (MemberCall alternative : call.alternatives) {
                commonType = compiler.getTypeResolver().getCommonType(
                        commonType, inferElementType(ast, memberExpr, args, typeArgs, alternative));
            }
            return commonType == null ? GenericTypeInfo.ElementType.OBJECT.withTypeInfo(GenericTypeInfo.NEVER) : commonType;
        }
        if (call.location != null) {
            return functionalInterfaceProcessor.getReturnElementType(functionalInterfaceProcessor
                    .resolveTypeArguments(call.location.getElementType(), typeArgs, args));
        }
        if (call.isText) {
            return new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_STRING, null);
        }
        if (call.method != null) {
            return getReturnType(
                    call, CallUtils.getTypeArguments(compiler, call.receiver, call.method, typeArgs, call.args));
        }
        BaseApiCallProcessor.ApiCall apiCall = new BaseApiCallProcessor.ApiCall(ast, memberExpr.getObj(), call.receiver,
                call.methodName, args, null, compiler.getTypeResolver().toTypeArguments(typeArgs));
        GenericTypeInfo.ElementType elementType = call.apiProcessor.getReturnedElementType(apiCall);
        if (elementType != null) {
            return new GenericTypeInfo.ElementType(elementType.getBoxedType(), elementType.genericTypeInfo());
        }
        String returnType = call.apiProcessor.getReturnType(call.receiver.type(), call.methodName);
        return new GenericTypeInfo.ElementType(returnType == null ? ConstantJavaType.LJAVA_LANG_OBJECT : returnType,
                call.apiProcessor.inferTypeInfo(apiCall));
    }

    /**
     * Is a value declared with an imported class of Java, so that its own methods go before the ones of JavaScript.
     */
    private boolean isImported(GenericTypeInfo.ElementType receiverType) {
        if (!receiverType.isKind(GenericTypeInfo.Kind.CLASS)) {
            return false;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry()
                .resolveByInternalName(TypeConversionUtils.descriptorToInternalName(receiverType.type()));
        return typeInfo != null && typeInfo.isImported();
    }

    /**
     * Is a call {@code value.toString()} for a value whose Java text differs from the one of JavaScript.
     */
    private boolean isTextConversion(String receiverType, String methodName, List<Swc4jAstExprOrSpread> args) {
        return ConstantJavaMethod.METHOD_TO_STRING.equals(methodName) && args.isEmpty() && receiverType != null
                && !ConstantJavaType.ABBR_VOID.equals(receiverType)
                && (ValueConversionUtils.getEnumValueType(compiler, receiverType) != null
                || TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(receiverType))
                || switch (receiverType) {
            case ConstantJavaType.LJAVA_LANG_NUMBER, ConstantJavaType.LJAVA_LANG_OBJECT,
                 ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP -> true;
            default -> false;
        });
    }

    private MemberCall resolve(ISwc4jAst ast, Swc4jAstMemberExpr memberExpr, List<Swc4jAstExprOrSpread> args)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstMemberProp prop = memberExpr.getProp();
        String name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
        if (name == null) {
            ValueLocation location = getFunctionLocation(ValueLocation.of(compiler, memberExpr));
            if (location != null) {
                return MemberCall.ofLocation(null, null, location);
            }
            throw getException(memberExpr, "Could not determine method name");
        }
        List<Argument> arguments = CallUtils.inferArguments(compiler, args, "method calls");
        String memberName = prop instanceof Swc4jAstPrivateName ? MemberResolver.getPrivateName(name) : name;
        MemberResolver memberResolver = compiler.getMemberResolver();
        String classInternalName = ValueLocation.getClassReference(compiler, memberExpr.getObj());
        if (classInternalName != null) {
            memberResolver.checkNamespaceMember(ast, classInternalName, memberName);
            MemberResolver.ResolvedMethod method =
                    memberResolver.findMethod(ast, classInternalName, memberName, arguments, null);
            if (method == null) {
                ValueLocation location = getFunctionLocation(ValueLocation.of(compiler, memberExpr));
                if (location == null) {
                    memberResolver.checkPendingMember(classInternalName, memberName);
                    throw CallUtils.getNotFoundException(
                            compiler, ast, classInternalName.replace('/', '.') + "." + memberName, arguments);
                }
                return MemberCall.ofLocation(null, name, location);
            }
            if (!method.methodInfo().isStatic()) {
                throw getException(ast,
                        "Method is not static: " + classInternalName.replace('/', '.') + "." + memberName);
            }
            return new MemberCall(null, null, name, arguments, method, null, null, false, List.of());
        }
        return resolve(ast, memberExpr, args, compiler.getTypeResolver().inferElementType(memberExpr.getObj()));
    }

    /**
     * Find the method for a receiver of a type.
     */
    private MemberCall resolve(
            ISwc4jAst ast,
            Swc4jAstMemberExpr memberExpr,
            List<Swc4jAstExprOrSpread> args,
            GenericTypeInfo.ElementType receiver) throws Swc4jByteCodeCompilerException {
        String name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
        String memberName = memberExpr.getProp() instanceof Swc4jAstPrivateName
                ? MemberResolver.getPrivateName(name) : name;
        List<Argument> arguments = CallUtils.inferArguments(compiler, args, "method calls");
        MemberResolver memberResolver = compiler.getMemberResolver();
        String receiverType = receiver.type();
        if (isTextConversion(receiverType, memberName, args)) {
            var members = receiver.genericTypeInfo() == null ? null : receiver.genericTypeInfo().getMembers();
            if (members != null && members.containsKey(memberName)
                    && !LiteralTypeUtils.inheritedText(memberName, members.get(memberName))) {
                ValueLocation location = getFunctionLocation(ValueLocation.of(compiler, memberExpr, receiver));
                if (location == null) {
                    throw getException(memberExpr, "toString is not a function");
                }
                return MemberCall.ofLocation(receiver, name, location);
            }
            return new MemberCall(receiverType, receiver, name, arguments, null, null, null, true, List.of());
        }
        if (receiverType == null || TypeConversionUtils.isPrimitiveType(receiverType)
                || ConstantJavaType.ABBR_VOID.equals(receiverType)) {
            throw getException(memberExpr, "Method '" + memberName + "' cannot be called on type "
                    + (receiverType == null ? "null" : TypeConversionUtils.descriptorToTypeName(receiverType)));
        }
        // Source properties take precedence over methods inherited from Object or the backing map.
        var info = receiver.genericTypeInfo();
        String declaredOwner = TypeConversionUtils.isObjectDescriptor(receiverType)
                ? TypeConversionUtils.descriptorToInternalName(receiverType) : null;
        var declared = declaredOwner == null ? null : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(declaredOwner);
        if (info != null && (info.getMembers() != null && info.getMembers().containsKey(memberName)
                || info.isRecord() && memberExpr.getProp() instanceof Swc4jAstComputedPropName)
                || declared != null && declared.isDeclaredInTypeScript() && (memberResolver.findProperty(declaredOwner, memberName) != null
                || memberResolver.findField(declaredOwner, memberName) != null)) {
            ValueLocation location = getFunctionLocation(ValueLocation.of(compiler, memberExpr, receiver));
            if (location != null && !location.isOptionalMethod()) {
                return MemberCall.ofLocation(receiver, name, location);
            }
        }
        BaseApiCallProcessor apiProcessor = getApiProcessor(receiverType);
        MemberCall apiCall = new MemberCall(receiverType,
                receiver.withTypeInfo(compiler.getMemberResolver().getCollectionTypeInfo(receiver)),
                name, arguments, null, apiProcessor, null, false, List.of());
        if (TypeConversionUtils.isArrayDescriptor(receiverType)) {
            ValueLocation location = getFunctionLocation(ValueLocation.of(compiler, memberExpr, receiver));
            return location == null ? apiCall : MemberCall.ofLocation(receiver, name, location);
        }
        if (apiProcessor != null && !isImported(receiver) && apiProcessor.getReturnType(receiverType, name) != null) {
            return apiCall;
        }
        // The value of an intersection type has the methods of all its types
        for (GenericTypeInfo.ElementType type : receiver.isKind(GenericTypeInfo.Kind.INTERSECTION)
                ? receiver.genericTypeInfo().getElementTypes() : List.of(receiver)) {
            BaseApiCallProcessor typeProcessor = type == receiver ? null : getApiProcessor(type.type());
            if (typeProcessor != null && typeProcessor.getReturnType(type.type(), name) != null) {
                return new MemberCall(receiverType, type, name, arguments, null, typeProcessor, null, false, List.of());
            }
            if (!TypeConversionUtils.isObjectDescriptor(type.type())) {
                continue;
            }
            String owner = TypeConversionUtils.descriptorToInternalName(type.type());
            MemberResolver.ResolvedMethod method =
                    memberResolver.findMethod(ast, owner, memberName, arguments, type.type());
            if (method != null) {
                if (method.methodInfo().isStatic()) {
                    throw getException(ast, "Method is static: " + owner.replace('/', '.') + "." + memberName);
                }
                return new MemberCall(receiverType, type, name, arguments, method, null, null, false, List.of());
            }
        }
        // A property can hold a function
        ValueLocation location = getFunctionLocation(ValueLocation.of(compiler, memberExpr, receiver));
        if (location != null) {
            return MemberCall.ofLocation(receiver, name, location);
        }
        if (apiProcessor != null) {
            return apiCall;
        }
        String owner = TypeConversionUtils.descriptorToInternalName(receiverType);
        memberResolver.checkPendingMember(owner, memberName);
        BaseApiCallProcessor valueProcessor =
                ConstantJavaType.LJAVA_LANG_STRING.equals(ValueConversionUtils.getEnumValueType(compiler, receiverType))
                        ? stringProcessor : null;
        if (valueProcessor != null && valueProcessor.getReturnType(ConstantJavaType.LJAVA_LANG_STRING, name) != null) {
            // A member of an enum has the methods of its value
            return new MemberCall(receiverType, new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_STRING, null),
                    name, arguments, null, valueProcessor, null, false, List.of());
        }
        if (receiver.isKind(GenericTypeInfo.Kind.UNION) && receiver.genericTypeInfo().getElementTypes().stream()
                .noneMatch(type -> ArithmeticUtils.isUnknown(compiler, type))) {
            return resolveAlternatives(ast, memberExpr, args, receiver, name);
        }
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(receiverType)) {
            throw getException(ast, "The method " + memberName + "() cannot be called, because the type of "
                    + AstUtils.getSourceText(compiler, memberExpr.getObj())
                    + " is not known. Declare its type or cast it");
        }
        throw CallUtils.getNotFoundException(compiler, ast, owner.replace('/', '.') + "." + memberName, arguments);
    }

    /**
     * Find the method in each type of a union. An object of an interface is checked last, because its class does not have
     * to declare the interface.
     */
    private MemberCall resolveAlternatives(
            ISwc4jAst ast,
            Swc4jAstMemberExpr memberExpr,
            List<Swc4jAstExprOrSpread> args,
            GenericTypeInfo.ElementType receiver,
            String name) throws Swc4jByteCodeCompilerException {
        List<MemberCall> alternatives = new ArrayList<>();
        int classCount = 0;
        for (GenericTypeInfo.ElementType type : receiver.genericTypeInfo().getElementTypes()) {
            GenericTypeInfo.ElementType boxedType =
                    new GenericTypeInfo.ElementType(type.getBoxedType(), type.genericTypeInfo());
            boolean isClass = !ConstantJavaType.LJAVA_LANG_OBJECT.equals(boxedType.type())
                    && !compiler.getObjectLiteralProcessor().isInstanceType(boxedType.type());
            alternatives.add(isClass ? classCount++ : alternatives.size(), resolve(ast, memberExpr, args, boxedType));
        }
        return new MemberCall(receiver.type(), receiver, name, List.of(), null, null, null, false, alternatives);
    }

    /**
     * The target of a call: a method, a JavaScript method, or a function in a field.
     */
    private record MemberCall(
            String valueType,
            GenericTypeInfo.ElementType receiver,
            String methodName,
            List<Argument> args,
            MemberResolver.ResolvedMethod method,
            BaseApiCallProcessor apiProcessor,
            ValueLocation location,
            boolean isText,
            List<MemberCall> alternatives) {
        private static MemberCall ofLocation(
                GenericTypeInfo.ElementType receiver, String methodName, ValueLocation location) {
            return new MemberCall(receiver == null ? null : receiver.type(), receiver, methodName, List.of(), null, null,
                    location, false, List.of());
        }
    }
}
