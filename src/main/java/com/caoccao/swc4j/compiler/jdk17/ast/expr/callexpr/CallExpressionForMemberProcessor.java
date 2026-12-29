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

import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateName;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstMemberProp;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamInstantiation;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LineNumberUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.StringApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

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
            boolean hasReceiver) throws Swc4jByteCodeCompilerException {
        MemberCall call = resolve(ast, memberExpr, args);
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
            call.location.generateLoad(code, classWriter);
        }
        if (call.location != null) {
            functionalInterfaceProcessor.generateCall(
                    code, classWriter, ast, call.location.getElementType(), args);
        } else if (call.isText) {
            StringApiUtils.convertToString(code, classWriter, call.receiver.type());
        } else if (call.method != null) {
            ValueConversionUtils.generateCast(compiler, code, classWriter, call.valueType, call.receiver.type());
            Map<Object, GenericTypeInfo.ElementType> typeArguments =
                    CallUtils.getTypeArguments(compiler, call.receiver, call.method, typeArgs, call.args);
            CallUtils.generateCall(compiler, code, classWriter, ast, call.args, call.method, typeArguments);
            // A method that returns this keeps the type of the receiver
            ValueConversionUtils.generateCast(compiler, code, classWriter,
                    CallUtils.getReturnType(call.method, typeArguments).type(), getReturnType(call, typeArguments).type());
        } else {
            ValueConversionUtils.generateCast(compiler, code, classWriter, call.valueType, call.receiver.type());
            LineNumberUtils.setLineNumber(compiler, code, ast);
            call.apiProcessor.generateCall(code, classWriter, new BaseApiCallProcessor.ApiCall(
                    ast, memberExpr.getObj(), call.receiver, call.methodName, args,
                    returnTypeInfo == null ? null : returnTypeInfo.genericTypeInfo()));
            GenericTypeInfo.ElementType elementType = getReturnedElementType(call);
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
            case ConstantJavaType.LJAVA_UTIL_ARRAYLIST, ConstantJavaType.LJAVA_UTIL_LIST -> arrayListProcessor;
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
        return isJavaCollection
                ? new GenericTypeInfo.ElementType(type.type(), GenericTypeInfo.ofClass(List.of())) : type;
    }

    private GenericTypeInfo.ElementType getReturnedElementType(MemberCall call) {
        if (call.apiProcessor != arrayListProcessor
                || !CallExpressionForArrayListProcessor.isReturningElement(call.methodName)) {
            return null;
        }
        GenericTypeInfo genericTypeInfo = call.receiver.genericTypeInfo();
        return genericTypeInfo == null || !genericTypeInfo.isArray() ? null : genericTypeInfo.getElementType();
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
        MemberCall call = resolve(ast, memberExpr, args);
        if (call.location != null) {
            return functionalInterfaceProcessor.getReturnElementType(call.location.getElementType());
        }
        if (call.isText) {
            return new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_STRING, null);
        }
        if (call.method != null) {
            return getReturnType(
                    call, CallUtils.getTypeArguments(compiler, call.receiver, call.method, typeArgs, call.args));
        }
        GenericTypeInfo.ElementType elementType = getReturnedElementType(call);
        if (elementType != null) {
            return new GenericTypeInfo.ElementType(elementType.getBoxedType(), elementType.genericTypeInfo());
        }
        String returnType = call.apiProcessor.getReturnType(call.receiver.type(), call.methodName);
        return new GenericTypeInfo.ElementType(returnType == null ? ConstantJavaType.LJAVA_LANG_OBJECT : returnType,
                call.apiProcessor.inferTypeInfo(new BaseApiCallProcessor.ApiCall(
                        ast, memberExpr.getObj(), call.receiver, call.methodName, args, null)));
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
                && (TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(receiverType))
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
            return new MemberCall(null, null, name, arguments, method, null, null, false);
        }
        GenericTypeInfo.ElementType receiver = compiler.getTypeResolver().inferElementType(memberExpr.getObj());
        String receiverType = receiver.type();
        if (isTextConversion(receiverType, memberName, args)) {
            return new MemberCall(receiverType, receiver, name, arguments, null, null, null, true);
        }
        if (receiverType == null || TypeConversionUtils.isPrimitiveType(receiverType)
                || ConstantJavaType.ABBR_VOID.equals(receiverType)) {
            throw getException(memberExpr, "Method '" + memberName + "' cannot be called on type "
                    + (receiverType == null ? "null" : TypeConversionUtils.descriptorToTypeName(receiverType)));
        }
        BaseApiCallProcessor apiProcessor = getApiProcessor(receiverType);
        MemberCall apiCall = new MemberCall(receiverType, receiver, name, arguments, null, apiProcessor, null, false);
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
                return new MemberCall(receiverType, type, name, arguments, null, typeProcessor, null, false);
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
                return new MemberCall(receiverType, type, name, arguments, method, null, null, false);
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
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(receiverType)) {
            throw getException(ast, "The method " + memberName + "() cannot be called, because the type of "
                    + AstUtils.getSourceText(compiler, memberExpr.getObj())
                    + " is not known. Declare its type or cast it");
        }
        throw CallUtils.getNotFoundException(compiler, ast, owner.replace('/', '.') + "." + memberName, arguments);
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
            boolean isText) {
        private static MemberCall ofLocation(
                GenericTypeInfo.ElementType receiver, String methodName, ValueLocation location) {
            return new MemberCall(receiver == null ? null : receiver.type(), receiver, methodName, List.of(), null, null,
                    location, false);
        }
    }
}
